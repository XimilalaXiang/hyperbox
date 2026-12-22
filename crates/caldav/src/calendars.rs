//! The calendars of a home: one PROPFIND Depth 1, as Thunderbird and Evolution list them.

use hyperbox_core::contract::Result;
use reqwest::Url;

use crate::CalDav;
use crate::dav::{self, Ask, Depth};
use crate::xml::{Element, Ns};

const PROPS: &str = "<d:resourcetype/><d:displayname/><a:calendar-color/>\
<c:supported-calendar-component-set/><d:current-user-privilege-set/>\
<d:supported-report-set/><d:sync-token/><cs:getctag/>";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    /// The collection's path on the home's host; the id of the calendar.
    pub href: String,
    pub name: String,
    /// `#rrggbb`; the alpha of Apple's `#rrggbbaa` is dropped.
    pub color: Option<String>,
    pub writable: bool,
    pub sync: SyncSupport,
}

/// How the read sync can find changes (RFC 6578 first, then the ctag, then a listing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncSupport {
    /// The collection has a `DAV:sync-token`: `sync-collection` works.
    pub collection: bool,
    /// The collection has a `getctag`: one cheap PROPFIND says whether anything changed.
    pub ctag: bool,
}

impl CalDav {
    /// Every calendar of the home that can hold events. The home itself, a collection that
    /// holds only tasks or journals, an inbox, an outbox and an href on another host are left
    /// out.
    pub async fn calendars(&self) -> Result<Vec<Calendar>> {
        let answer = self
            .dav
            .propfind(&self.home, Depth::One, PROPS, Ask::SMALL)
            .await?;
        let multistatus = dav::multistatus(&answer)?;
        Ok(dav::responses(&multistatus)
            .filter_map(|r| {
                let (cal, advertised_sync) = calendar_with_reports(&self.home, r)?;
                if let Some(supported) = advertised_sync {
                    self.record_sync_collection_support(&cal.href, supported);
                }
                Some(cal)
            })
            .collect())
    }
}

fn calendar_with_reports(home: &Url, response: &Element) -> Option<(Calendar, Option<bool>)> {
    let url = dav::same_origin(home, dav::href(response)?).ok()?;
    dav::prop(response, Ns::Dav, "resourcetype")?.child(Ns::CalDav, "calendar")?;
    // RFC 4791 5.2.3: without the property, the collection takes every component.
    if let Some(set) = dav::prop(response, Ns::CalDav, "supported-calendar-component-set") {
        let events = set.children(Ns::CalDav, "comp").any(|c| {
            c.attribute("name")
                .is_some_and(|n| n.eq_ignore_ascii_case("VEVENT"))
        });
        if !events {
            return None;
        }
    }
    let name = dav::prop(response, Ns::Dav, "displayname")
        .map(Element::text)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| last_segment(&url));
    // Without the property the server does not say; a write then fails with Rejected.
    let writable = dav::prop(response, Ns::Dav, "current-user-privilege-set").is_none_or(|set| {
        set.children(Ns::Dav, "privilege").any(|p| {
            ["all", "write", "write-content"]
                .iter()
                .any(|name| p.child(Ns::Dav, name).is_some())
        })
    });
    let has_sync_token =
        dav::prop(response, Ns::Dav, "sync-token").is_some_and(|t| !t.text().is_empty());
    let advertised_sync = supports_sync_collection(response);
    let cal = Calendar {
        href: url.path().to_owned(),
        name,
        color: dav::prop(response, Ns::Apple, "calendar-color").and_then(|c| color(c.text())),
        writable,
        sync: SyncSupport {
            collection: advertised_sync.unwrap_or(has_sync_token),
            ctag: dav::prop(response, Ns::CalendarServer, "getctag")
                .is_some_and(|t| !t.text().is_empty()),
        },
    };
    Some((cal, advertised_sync))
}

/// Whether a non-empty `DAV:supported-report-set` advertises `DAV:sync-collection` (RFC 3253
/// 3.1.5, RFC 6578 3.1). `None` when the property is absent or empty.
fn supports_sync_collection(response: &Element) -> Option<bool> {
    let set = dav::prop(response, Ns::Dav, "supported-report-set")?;
    let mut reports = set.children(Ns::Dav, "supported-report").peekable();
    reports.peek()?;
    Some(reports.any(|sr| {
        sr.child(Ns::Dav, "report")
            .is_some_and(|r| r.child(Ns::Dav, "sync-collection").is_some())
    }))
}

/// `#rrggbb` from `#rrggbb` or `#rrggbbaa`.
fn color(value: &str) -> Option<String> {
    let hex = value.strip_prefix('#')?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    // Only ASCII is left, so the slice is on a char boundary.
    Some(format!("#{}", hex[..6].to_ascii_lowercase()))
}

fn last_segment(url: &Url) -> String {
    url.path_segments()
        .and_then(|mut s| s.rfind(|s| !s.is_empty()))
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::{parse, tests::broken};

    const LISTING: &str = r##"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav" xmlns:a="http://apple.com/ns/ical/" xmlns:cs="http://calendarserver.org/ns/">
<d:response><d:href>/cal/work/</d:href><d:propstat><d:prop>
<d:resourcetype><d:collection/><c:calendar/></d:resourcetype><d:displayname>Work</d:displayname>
<a:calendar-color>#FF2968FF</a:calendar-color>
<c:supported-calendar-component-set><c:comp name="VEVENT"/></c:supported-calendar-component-set>
<d:current-user-privilege-set><d:privilege><d:write/></d:privilege></d:current-user-privilege-set>
<d:sync-token>t1</d:sync-token><cs:getctag>c1</cs:getctag>
</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response></d:multistatus>"##;

    #[test]
    fn a_broken_listing_never_panics() {
        let home = Url::parse("https://dav.example.com/cal/").unwrap();
        let whole = parse(LISTING.as_bytes()).unwrap();
        let found: Vec<_> = dav::responses(&whole)
            .filter_map(|r| calendar_with_reports(&home, r).map(|(c, _)| c))
            .collect();
        assert_eq!(found.len(), 1);
        for body in broken(LISTING, 20_000) {
            if let Ok(root) = parse(&body) {
                let _: Vec<_> = dav::responses(&root)
                    .filter_map(|r| calendar_with_reports(&home, r).map(|(c, _)| c))
                    .collect();
            }
        }
    }

    /// Server XML that no RFC allows: bad colors, props missing or failed, odd component sets.
    const HOSTILE: &str = r##"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav" xmlns:a="http://apple.com/ns/ical/">
<d:response><d:href>/cal/a/</d:href><d:propstat><d:prop>
<d:resourcetype><d:collection/><c:calendar/></d:resourcetype><d:displayname>A</d:displayname>
<a:calendar-color>rgb(255, 0, 0)</a:calendar-color>
<c:supported-calendar-component-set><c:comp name="vevent"/></c:supported-calendar-component-set>
</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/cal/b/</d:href><d:propstat><d:prop>
<d:resourcetype><d:collection/><c:calendar/></d:resourcetype><d:displayname></d:displayname>
<a:calendar-color>#12345</a:calendar-color>
</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>
<d:propstat><d:prop><c:supported-calendar-component-set><c:comp name="VTODO"/></c:supported-calendar-component-set>
</d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat></d:response>
<d:response><d:href>/cal/tasks/</d:href><d:propstat><d:prop>
<d:resourcetype><c:calendar/></d:resourcetype>
<c:supported-calendar-component-set><c:comp name="VTODO"/><c:comp/></c:supported-calendar-component-set>
</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/cal/nostatus/</d:href><d:propstat><d:prop>
<d:resourcetype><c:calendar/></d:resourcetype></d:prop></d:propstat></d:response>
<d:response><d:propstat><d:prop><d:resourcetype><c:calendar/></d:resourcetype></d:prop>
<d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/cal/plain/</d:href></d:response>
<d:response><d:href>https://other.example.net/cal/c/</d:href><d:propstat><d:prop>
<d:resourcetype><c:calendar/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/cal/d/</d:href><d:propstat><d:prop>
<d:resourcetype><c:calendar/></d:resourcetype><a:calendar-color>#ABCDEFAB</a:calendar-color>
</d:prop><d:status>HTTP/1.1 999 Odd</d:status></d:propstat></d:response>
</d:multistatus>"##;

    fn list(body: &[u8]) -> Option<Vec<Calendar>> {
        let home = Url::parse("https://dav.example.com/cal/").unwrap();
        let root = parse(body).ok()?;
        Some(
            dav::responses(&root)
                .filter_map(|r| calendar_with_reports(&home, r).map(|(c, _)| c))
                .collect(),
        )
    }

    #[test]
    fn hostile_listings_never_panic_and_keep_only_event_calendars_on_the_home_host() {
        let found = list(HOSTILE.as_bytes()).unwrap();
        let summary: Vec<_> = found
            .iter()
            .map(|c| (c.href.as_str(), c.name.as_str(), c.color.as_deref()))
            .collect();
        // b's failed component set counts as missing: it takes every component.
        assert_eq!(
            summary,
            [("/cal/a/", "A", None), ("/cal/b/", "b", None)],
            "{found:?}"
        );
        for body in broken(HOSTILE, 20_000) {
            let _ = list(&body);
        }
        // A name and a color as long as an answer may be.
        let huge = "N".repeat(400_000);
        let body = LISTING
            .replace(">Work<", &format!(">{huge}<"))
            .replace("#FF2968FF", &"#".repeat(400_000));
        let found = list(body.as_bytes()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name.len(), huge.len());
        assert_eq!(found[0].color, None);
    }

    #[test]
    fn a_color_keeps_rgb_and_drops_alpha() {
        assert_eq!(color("#FF2968FF").as_deref(), Some("#ff2968"));
        assert_eq!(color("#0a0B0c").as_deref(), Some("#0a0b0c"));
        assert_eq!(color("#ff29"), None);
        assert_eq!(color("red"), None);
        assert_eq!(color("#ééé"), None);
        assert_eq!(color("#gg2968"), None);
        // Eight bytes whose sixth is inside a two-byte char.
        assert_eq!(color("#abcdeéx"), None);
    }

    #[test]
    fn supported_report_set_decides_sync_collection_support() {
        // cPanel-style supported-report-set without DAV:sync-collection.
        let cpanel = r#"<D:multistatus xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:D="DAV:">
<D:response><D:href>/cal/calendar/</D:href><D:propstat><D:prop>
<D:resourcetype><D:collection/><C:calendar/></D:resourcetype>
<D:sync-token>stale-token</D:sync-token>
<D:supported-report-set>
  <D:supported-report><D:report><D:expand-property/></D:report></D:supported-report>
  <D:supported-report><D:report><C:calendar-multiget/></D:report></D:supported-report>
  <D:supported-report><D:report><C:calendar-query/></D:report></D:supported-report>
</D:supported-report-set>
</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response></D:multistatus>"#;
        let found = list(cpanel.as_bytes()).unwrap();
        assert_eq!(found.len(), 1);
        assert!(!found[0].sync.collection);

        // Advertises DAV:sync-collection even without a PROPFIND sync-token.
        let with_sync = r#"<D:multistatus xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:D="DAV:">
<D:response><D:href>/cal/calendar/</D:href><D:propstat><D:prop>
<D:resourcetype><D:collection/><C:calendar/></D:resourcetype>
<D:supported-report-set>
  <D:supported-report><D:report><D:sync-collection/></D:report></D:supported-report>
  <D:supported-report><D:report><C:calendar-multiget/></D:report></D:supported-report>
</D:supported-report-set>
</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response></D:multistatus>"#;
        let found = list(with_sync.as_bytes()).unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].sync.collection);

        // An empty supported-report-set falls back to sync-token.
        let empty_set = r#"<D:multistatus xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:D="DAV:">
<D:response><D:href>/cal/calendar/</D:href><D:propstat><D:prop>
<D:resourcetype><D:collection/><C:calendar/></D:resourcetype>
<D:sync-token>t1</D:sync-token>
<D:supported-report-set/>
</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response></D:multistatus>"#;
        let found = list(empty_set.as_bytes()).unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].sync.collection);
    }
}

// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the query string of the memory routes, read by hand. axum's
//! own extractors answer a parameter they cannot read in text/plain —
//! under `/api/` every refusal is the one shape instead. So the routes
//! take the query as a plain map (which cannot fail) and ask it here:
//! whatever is wrong — a word where a number was wanted, a number out of
//! its range, a date that is not one — is 400 `BAD_REQUEST`, and the
//! message names the parameter.
//!
//! The dates are the engine's format's: a day (`YYYY-MM-DD`) or an RFC
//! 3339 datetime in UTC, to the second. `since`/`until` bound a DAY, as
//! the review page reads them (from the midnight, to the last second);
//! `at` is any RFC 3339 instant, read as the instant it names.

use std::collections::HashMap;

use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};
use ulid::Ulid;

use super::ApiError;

/// The query string as the routes take it: every parameter by name (the
/// last value, when it is given more than once).
pub(super) type Args = HashMap<String, String>;

/// The value of a parameter that says something: an empty one says
/// nothing.
pub(super) fn text<'a>(args: &'a Args, name: &str) -> Option<&'a str> {
    args.get(name)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
}

/// A parameter the route cannot do without.
pub(super) fn required<'a>(args: &'a Args, name: &str) -> Result<&'a str, ApiError> {
    args.get(name)
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request(format!("{name} is required")))
}

/// A count: `default` when the parameter is absent, else a whole number
/// from `low` to `high`, both included.
pub(super) fn count(
    args: &Args,
    name: &str,
    default: usize,
    low: usize,
    high: usize,
) -> Result<usize, ApiError> {
    match text(args, name) {
        None => Ok(default),
        Some(value) => value
            .parse::<usize>()
            .ok()
            .filter(|n| (*n >= low) && (*n <= high))
            .ok_or_else(|| {
                ApiError::bad_request(format!(
                    "{name} must be a whole number from {low} to {high}"
                ))
            }),
    }
}

/// An instant as the engine's format reads one: a day (from its
/// midnight) or an RFC 3339 datetime in UTC — which keeps its time.
pub(super) fn instant(args: &Args, name: &str) -> Result<Option<OffsetDateTime>, ApiError> {
    text(args, name)
        .map(|value| {
            engramma_core::Validity::parse(value)
                .map_err(|e| e.to_string())
                .and_then(|validity| match validity.1 {
                    None => Ok(validity.0.midnight().assume_utc()),
                    Some((hour, minute, second)) => validity
                        .0
                        .with_hms(hour, minute, second)
                        .map(|at| at.assume_utc())
                        .map_err(|e| e.to_string()),
                })
                .map_err(|e| ApiError::bad_request(format!("{name}: {e}")))
        })
        .transpose()
}

/// The bound of a day in the query string: from the midnight of the day
/// (`end` false) or to its last second (`end` true). An absent or empty
/// parameter is no bound.
pub(super) fn day(args: &Args, name: &str, end: bool) -> Result<Option<OffsetDateTime>, ApiError> {
    match text(args, name) {
        Some(value) => day_of(name, value, end),
        None => Ok(None),
    }
}

/// The bound of a day given as a value — in a query string or in a
/// body: the review page's own reading of `since`/`until`. An empty
/// value is no bound.
pub(super) fn day_of(
    name: &str,
    value: &str,
    end: bool,
) -> Result<Option<OffsetDateTime>, ApiError> {
    crate::review::parse_day_param(value, end)
        .map_err(|why| ApiError::bad_request(format!("{name}: {why}")))
}

/// An RFC 3339 instant: any offset, any precision, read as the instant it
/// names.
pub(super) fn rfc3339(args: &Args, name: &str) -> Result<Option<OffsetDateTime>, ApiError> {
    text(args, name)
        .map(|value| {
            OffsetDateTime::parse(value, &Rfc3339)
                .map(|at| at.to_offset(UtcOffset::UTC))
                .map_err(|e| {
                    ApiError::bad_request(format!("{name} is not an RFC 3339 instant: {e}"))
                })
        })
        .transpose()
}

/// An id: a whole ULID.
pub(super) fn ulid(args: &Args, name: &str) -> Result<Option<Ulid>, ApiError> {
    text(args, name)
        .map(|value| {
            Ulid::from_string(value)
                .map_err(|_| ApiError::bad_request(format!("{name} is not a ULID")))
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;

    fn args(pairs: &[(&str, &str)]) -> Args {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    /// What a refusal is: its status, and the message a person reads.
    fn is_bad_request<T: std::fmt::Debug>(result: Result<T, ApiError>) -> String {
        let refusal = result.unwrap_err();
        let (status, _, message) = refusal.parts();
        assert_eq!(status, StatusCode::BAD_REQUEST);
        message.to_string()
    }

    /// What a value is, or why the route refused it.
    fn got<T>(result: Result<T, ApiError>) -> T {
        result.unwrap_or_else(|refusal| panic!("a good query was refused: {refusal:?}"))
    }

    /// An instant as the tests compare them: RFC 3339, in UTC.
    fn rfc3339_of(at: OffsetDateTime) -> String {
        at.format(&Rfc3339).unwrap(/* t */)
    }

    #[test]
    fn a_count_is_a_whole_number_in_its_range() {
        // absent, or empty: the default
        assert_eq!(got(count(&Args::new(), "limit", 30, 0, 200)), 30);
        assert_eq!(got(count(&args(&[("limit", "")]), "limit", 30, 0, 200)), 30);
        for (value, wanted) in [("0", 0), ("200", 200), ("7", 7)] {
            assert_eq!(
                got(count(&args(&[("limit", value)]), "limit", 30, 0, 200)),
                wanted,
                "{value}"
            );
        }
        // out of the range, or not a number at all
        for value in ["201", "-1", "abc", "1.5"] {
            assert_eq!(
                is_bad_request(count(&args(&[("limit", value)]), "limit", 30, 0, 200)),
                "limit must be a whole number from 0 to 200",
                "{value}"
            );
        }
        assert_eq!(
            is_bad_request(count(&args(&[("depth", "4")]), "depth", 1, 1, 3)),
            "depth must be a whole number from 1 to 3"
        );
    }

    #[test]
    fn a_required_parameter_says_something() {
        for query in [Args::new(), args(&[("q", "")]), args(&[("q", "  ")])] {
            assert_eq!(is_bad_request(required(&query, "q")), "q is required");
        }
        assert_eq!(got(required(&args(&[("q", "Rome")]), "q")), "Rome");
    }

    #[test]
    fn a_day_is_read_to_its_end() {
        let since = got(day(&args(&[("since", "2026-03-05")]), "since", false))
            .unwrap(/* t */);
        assert_eq!(rfc3339_of(since), "2026-03-05T00:00:00Z");
        let until = got(day(&args(&[("until", "2026-03-05")]), "until", true)).unwrap(/* t */);
        assert_eq!(rfc3339_of(until), "2026-03-05T23:59:59Z");
        // the day of a datetime is what counts, as on the review page
        let noon = got(day(&args(&[("since", "2026-03-05T12:30:00Z")]), "since", false))
            .unwrap(/* t */);
        assert_eq!(rfc3339_of(noon), "2026-03-05T00:00:00Z");
        // absent, or empty: no bound
        assert_eq!(got(day(&Args::new(), "since", false)), None);
        assert_eq!(got(day(&args(&[("since", "")]), "since", false)), None);
        assert_eq!(got(day_of("since", "", false)), None);
        // a word, a day that is not one, an offset the format forbids
        for value in ["soon", "2026-02-30", "2026-03-05T12:30:00+01:00"] {
            let message = is_bad_request(day(&args(&[("since", value)]), "since", false));
            assert!(message.starts_with("since: "), "{value}: {message}");
            assert!(message.contains(value), "{value}: {message}");
        }
    }

    #[test]
    fn an_instant_is_a_day_or_an_rfc_3339_datetime() {
        let day = got(instant(&args(&[("since", "2026-03-05")]), "since")).unwrap(/* t */);
        assert_eq!(rfc3339_of(day), "2026-03-05T00:00:00Z");
        // an instant keeps its time: it is not a day's bound
        let noon = got(instant(&args(&[("since", "2026-03-05T12:30:00Z")]), "since"))
            .unwrap(/* t */);
        assert_eq!(rfc3339_of(noon), "2026-03-05T12:30:00Z");
        assert_eq!(got(instant(&Args::new(), "since")), None);
        assert!(
            is_bad_request(instant(&args(&[("since", "soon")]), "since")).starts_with("since: ")
        );
    }

    #[test]
    fn an_rfc_3339_instant_takes_any_offset() {
        let at = got(rfc3339(&args(&[("at", "2026-03-05T12:00:00+02:00")]), "at"))
            .unwrap(/* t */);
        assert_eq!(rfc3339_of(at), "2026-03-05T10:00:00Z");
        assert_eq!(got(rfc3339(&Args::new(), "at")), None);
        // a day is no instant, a word neither
        for value in ["2026-03-05", "soon"] {
            assert!(
                is_bad_request(rfc3339(&args(&[("at", value)]), "at"))
                    .starts_with("at is not an RFC 3339 instant: "),
                "{value}"
            );
        }
    }

    #[test]
    fn an_id_is_a_whole_ulid() {
        let whole = "01AAAAAAAAAAAAAAAAAAAAAAAA";
        assert_eq!(
            got(ulid(&args(&[("cursor", whole)]), "cursor")),
            Some(Ulid::from_string(whole).unwrap(/* t */))
        );
        assert_eq!(got(ulid(&Args::new(), "cursor")), None);
        assert_eq!(
            is_bad_request(ulid(&args(&[("cursor", "zzz")]), "cursor")),
            "cursor is not a ULID"
        );
        // a prefix is no cursor: the whole id, or nothing
        assert!(ulid(&args(&[("cursor", &whole[..8])]), "cursor").is_err());
    }
}

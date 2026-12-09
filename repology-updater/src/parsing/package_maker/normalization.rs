// SPDX-FileCopyrightText: Copyright 2026 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::borrow::Cow;

#[derive(thiserror::Error, Debug)]
pub enum NormalizationError {
    // TODO: Add string args
    #[error("URL without schema")]
    UrlWithoutSchema,
    #[error("unsupported URL schema")]
    UrlUnsupportedSchema,
    #[error("URL is too long")]
    UrlTooLong,
    #[error("has leading or trailing whitespace")]
    NotTrimmed,
    #[error("empty string")]
    Empty,
    #[error("contains newlines")]
    ContainsNewlines,
}

pub fn normalize_string(input: Cow<'_, str>) -> Result<Cow<'_, str>, NormalizationError> {
    // XXX: while python impl did normalize the string here, we just check
    // for sanity as a baseline; will only inplement normalization if it's
    // actually needed
    if input.trim().len() != input.len() {
        return Err(NormalizationError::NotTrimmed);
    }
    if input.is_empty() {
        return Err(NormalizationError::Empty);
    }
    if input.as_ref().bytes().any(|c| c == b'\n' || c == b'\r') {
        return Err(NormalizationError::ContainsNewlines);
    }
    Ok(input)
}

pub fn lowercase_string(input: Cow<'_, str>) -> Cow<'_, str> {
    if input.as_bytes().iter().any(u8::is_ascii_uppercase) {
        let mut input = input.into_owned();
        input.make_ascii_lowercase();
        return input.into();
    }
    input
}

const MAX_URL_LEN: usize = 2047;

static ALLOWED_SCHEMAS: &[&str] = &[
    "bzr",
    "cvs",
    "ftp",
    "git",
    "git+http",
    "git+https",
    "gopher",
    "hg",
    "hg+http",
    "http",
    "https",
    "irc",
    "mirror",
    "mirrors",
    "svn",
    "svn+http",
    "svn+https",
];

pub fn normalize_url(input: Cow<'_, str>) -> Result<String, NormalizationError> {
    let input = normalize_string(input)?;
    if input.len() > MAX_URL_LEN {
        return Err(NormalizationError::UrlTooLong);
    }
    let Some(schema_pos) = input.find("://") else {
        return Err(NormalizationError::UrlWithoutSchema);
    };

    if let Cow::Owned(s) = &input {
        eprintln!("{}", s.capacity());
    }

    let url = if let Some(slash_pos) = input[schema_pos + 3..]
        .find('/')
        .map(|rel| schema_pos + 3 + rel)
    {
        let mut url = input.into_owned();
        url[0..slash_pos].make_ascii_lowercase();
        url
    } else if let Cow::Owned(owned) = &input
        && owned.capacity() > owned.len()
    {
        // avoid allocation by reusing excess capacity
        let mut url = input.into_owned();
        url.make_ascii_lowercase();
        url.push('/');
        url
    } else {
        let mut url = format!("{}/", input);
        url.make_ascii_lowercase();
        url
    };

    let schema = &url[0..schema_pos];
    if !ALLOWED_SCHEMAS.contains(&schema) {
        return Err(NormalizationError::UrlUnsupportedSchema);
    }

    Ok(url)
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    use std::assert_matches;

    const MAGIC_CAPACITY: usize = 0xff;

    #[test]
    fn test_lowercase_string() {
        assert_matches!(lowercase_string("foobar".into()), Cow::Borrowed(s) if s == "foobar");
        assert_matches!(lowercase_string("FooBar".into()), Cow::Owned(s) if s == "foobar");
        assert_matches!(lowercase_string("foobar".to_string().into()), Cow::Owned(s) if s == "foobar");
        assert_matches!(lowercase_string("FooBar".to_string().into()), Cow::Owned(s) if s == "foobar");
    }

    #[test]
    fn test_lowercase_string_no_realloc() {
        let mut input = String::with_capacity(MAGIC_CAPACITY);
        input.push_str("FooBar");
        let output = lowercase_string(input.into()).into_owned();
        assert_eq!(output.capacity(), MAGIC_CAPACITY);
    }

    #[test]
    fn test_normalize_string() {
        assert_matches!(normalize_string("FOO bar".into()).unwrap(), Cow::Borrowed(s) if s == "FOO bar");
        assert_matches!(normalize_string("FOO bar".to_string().into()).unwrap(), Cow::Owned(s) if s == "FOO bar");

        assert_matches!(
            normalize_string(" foo".into()).unwrap_err(),
            NormalizationError::NotTrimmed
        );
        assert_matches!(
            normalize_string("foo ".into()).unwrap_err(),
            NormalizationError::NotTrimmed
        );
        assert_matches!(
            normalize_string(" foo ".into()).unwrap_err(),
            NormalizationError::NotTrimmed
        );
        assert_matches!(
            normalize_string(" ".into()).unwrap_err(),
            NormalizationError::NotTrimmed
        );
        assert_matches!(
            normalize_string("".into()).unwrap_err(),
            NormalizationError::Empty
        );
        assert_matches!(
            normalize_string("foo\nbar".into()).unwrap_err(),
            NormalizationError::ContainsNewlines
        );
    }

    #[test]
    fn test_normalize_url() {
        assert_eq!(
            normalize_url("https://example.com/".into()).unwrap(),
            "https://example.com/"
        );
        assert_eq!(
            normalize_url("https://example.com/path".into()).unwrap(),
            "https://example.com/path"
        );
        assert_eq!(
            normalize_url("https://example.com".into()).unwrap(),
            "https://example.com/"
        );
        assert_eq!(
            normalize_url("HTTPS://EXAMPLE.COM".into()).unwrap(),
            "https://example.com/"
        );
        assert_eq!(
            normalize_url("HTTPS://EXAMPLE.COM/PATH".into()).unwrap(),
            "https://example.com/PATH"
        );
    }

    #[test]
    fn test_normalize_url_errors() {
        assert_matches!(
            normalize_url("  example.com  ".into()).unwrap_err(),
            NormalizationError::NotTrimmed
        );
        assert_matches!(
            normalize_url("example.com".into()).unwrap_err(),
            NormalizationError::UrlWithoutSchema
        );
        assert_matches!(
            normalize_url("finger://example.com".into()).unwrap_err(),
            NormalizationError::UrlUnsupportedSchema
        );
        assert_matches!(
            normalize_url(format!("https://example.com{}", "/foobar".repeat(300)).into())
                .unwrap_err(),
            NormalizationError::UrlTooLong
        );
    }

    #[test]
    fn test_normalize_url_no_realloc_has_capacity() {
        let mut input = String::with_capacity(MAGIC_CAPACITY);
        input.push_str("https://example.com");
        let output = normalize_url(input.into()).unwrap();
        assert_eq!(output, "https://example.com/");
        assert_eq!(output.capacity(), MAGIC_CAPACITY);
    }

    #[test]
    fn test_normalize_url_no_realloc_unchanged() {
        let mut input = String::with_capacity(MAGIC_CAPACITY);
        input.push_str("https://example.com/some/path");
        let output = normalize_url(input.into()).unwrap();
        assert_eq!(output, "https://example.com/some/path");
        assert_eq!(output.capacity(), MAGIC_CAPACITY);
    }
}

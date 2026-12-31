use axum::http::{HeaderName, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../web/dashboard/dist"]
struct Assets;

const HEADERS_FILE: &str = "_headers";

pub async fn serve_spa(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');

    if path != HEADERS_FILE
        && let Some(response) = asset(path)
    {
        return response;
    }

    // An unmatched /api path must be a 404, not index.html with a 200.
    if path.starts_with("api/") {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    asset("index.html").unwrap_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            "frontend not built — run `bun run build` in web/dashboard",
        )
            .into_response()
    })
}

#[must_use]
pub fn site_headers() -> Vec<(HeaderName, HeaderValue)> {
    Assets::get(HEADERS_FILE)
        .map_or_default(|file| headers_for_all_paths(&String::from_utf8_lossy(&file.data)))
}

fn headers_for_all_paths(text: &str) -> Vec<(HeaderName, HeaderValue)> {
    text.lines()
        .skip_while(|line| line.trim_end() != "/*")
        .skip(1)
        .take_while(|line| line.starts_with(' '))
        .filter_map(|line| {
            let (name, value) = line.trim().split_once(": ")?;
            Some((name.parse().ok()?, value.parse().ok()?))
        })
        .collect()
}

fn asset(path: &str) -> Option<Response> {
    let file = Assets::get(path)?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();

    // The unhashed files must not be cached as immutable, or no deploy can
    // replace them.
    let cache_control = match path {
        "index.html" => "no-cache",
        // The URL is fixed and public, so `immutable` would pin old artwork.
        "og-image.jpg" => "public, max-age=86400",
        _ => "public, max-age=31536000, immutable",
    };

    Some(
        (
            [
                (header::CONTENT_TYPE, mime.as_ref()),
                (header::CACHE_CONTROL, cache_control),
            ],
            file.data.into_owned(),
        )
            .into_response(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_rule_for_every_path_is_read() {
        let headers = headers_for_all_paths(
            "# comment\n/index.html\n  Cache-Control: no-cache\n\n\
             /*\n  X-Frame-Options: DENY\n  \
             Content-Security-Policy: default-src 'self'; img-src data: blob:\n\n\
             /*.js\n  Cache-Control: immutable\n",
        );
        let read: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.to_str().unwrap()))
            .collect();
        assert_eq!(
            read,
            [
                ("x-frame-options", "DENY"),
                (
                    "content-security-policy",
                    "default-src 'self'; img-src data: blob:"
                ),
            ]
        );
    }
}

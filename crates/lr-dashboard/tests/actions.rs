mod common;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use common::http::{dashboard, host, login, send};
use lr_abstractions::CancelRequest;
use lr_core::JobId;
use lr_dashboard::{CSRF_HEADER, LOG_TAIL_BYTES};

fn post(uri: &str, cookie: &str, csrf: Option<&str>, body: String) -> Request<Body> {
    let mut req = Request::post(uri)
        .header(header::HOST, host())
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(csrf) = csrf {
        req = req.header(CSRF_HEADER, csrf);
    }
    req.body(Body::from(body)).unwrap()
}

#[tokio::test]
async fn there_is_no_route_that_cancels_several_jobs_at_once() {
    let source = common::source();
    let dash = dashboard(source.clone());
    let router = dash.router(common::http::PORT);
    let (cookie, csrf) = login(&router, dash.launch_token()).await;
    let body = serde_json::json!({"jobs": ["j-run", "j-queued"], "reason": "bulk"}).to_string();
    let (status, _, _) = send(
        &router,
        post("/api/cancel-many", &cookie, Some(&csrf), body),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(source.cancels().is_empty());
}

#[tokio::test]
async fn cancel_reason_loses_control_characters() {
    let source = common::source();
    let dash = dashboard(source.clone());
    let router = dash.router(common::http::PORT);
    let (cookie, csrf) = login(&router, dash.launch_token()).await;
    let body = serde_json::json!({"job": "j-run", "reason": "stuck\n[fake] passed\r\u{1b}[31m"})
        .to_string();
    let (status, _, _) = send(&router, post("/api/cancel", &cookie, Some(&csrf), body)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        source.cancels(),
        [(
            JobId("j-run".into()),
            CancelRequest {
                actor: "dashboard:alex".into(),
                reason: Some("stuck [fake] passed  [31m".into()),
            }
        )]
    );
}

#[tokio::test]
async fn log_answer_is_a_bounded_tail() {
    let source = common::source();
    let line = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde\n";
    let log = format!(
        "FIRST LINE\n{}LAST LINE\n",
        line.repeat(LOG_TAIL_BYTES / line.len() + 10)
    );
    source.set_log(JobId("j-run".into()), log.clone().into_bytes());
    let dash = dashboard(source.clone());
    let router = dash.router(common::http::PORT);
    let (cookie, _) = login(&router, dash.launch_token()).await;
    let req = Request::get("/api/log/j-run")
        .header(header::HOST, host())
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    let (status, headers, text) = send(&router, req).await;
    assert_eq!(status, StatusCode::OK);
    assert!(text.len() <= LOG_TAIL_BYTES + 100, "{}", text.len());
    assert!(text.starts_with("[… "), "{}", &text[..60]);
    assert!(text.ends_with("LAST LINE\n"));
    assert!(!text.contains("FIRST LINE"));
    let cut: usize = headers["x-lr-log-cut"].to_str().unwrap().parse().unwrap();
    assert!(cut > 0);
    assert_eq!(&text[text.find('\n').unwrap() + 1..], &log[cut..]);
}

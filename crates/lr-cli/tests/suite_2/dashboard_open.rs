use clap::Parser;
use lr_cli::dashboard::{link_text, open_command};
use lr_cli::os_service::Os;

const URL: &str = "http://127.0.0.1:50679/?token=a&b=c";

#[test]
fn the_browser_is_opened_without_a_shell() {
    assert_eq!(
        open_command(Os::Windows, URL),
        (
            "rundll32".to_string(),
            vec!["url.dll,FileProtocolHandler".to_string(), URL.to_string()]
        )
    );
    assert_eq!(
        open_command(Os::MacOs, URL),
        ("open".to_string(), vec![URL.to_string()])
    );
    assert_eq!(
        open_command(Os::Linux, URL),
        ("xdg-open".to_string(), vec![URL.to_string()])
    );
}

#[test]
fn the_plain_url_stays_when_the_terminal_has_no_links() {
    assert_eq!(link_text(URL, false), URL);
}

#[test]
fn a_hyperlink_carries_the_url_as_its_text() {
    let text = link_text(URL, true);
    assert!(
        text.starts_with("\x1b]8;;http://127.0.0.1:50679/")
            && text.contains(&format!("\x1b\\{URL}\x1b]8;;")),
        "{text:?}"
    );
}

#[test]
fn dashboard_takes_open() {
    assert!(lr_cli::commands::Cli::try_parse_from(["localrunner", "dashboard", "--open"]).is_ok());
}

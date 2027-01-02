//! `oriath-gold-login`: the trade site's login page in a window of its own. Once the user is signed in, it prints the
//! session cookie for the process that started it and closes.

use std::cell::RefCell;
use std::io::{IsTerminal as _, Write as _};
use std::process::ExitCode;
use std::rc::Rc;

use gtk4::glib::{self, clone};
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Button, HeaderBar, Label, Orientation};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell as _};
use webkit6::prelude::*;
use webkit6::{LoadEvent, NetworkSession, WebView};

const SITE: &str = "https://www.pathofexile.com";
const COOKIE: &str = "POESESSID";

fn main() -> ExitCode {
    if std::io::stdout().is_terminal() {
        eprintln!("oriath-gold-login prints the session: run `oriath-gold login` instead");
        return ExitCode::FAILURE;
    }
    let found = Rc::new(RefCell::new(None));
    let app = Application::builder()
        .application_id("io.github.rzuasti.oriath-gold-login")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(clone!(
        #[strong]
        found,
        move |app| open(app, &found)
    ));
    app.run_with_args::<&str>(&[]);
    let Some(session) = found.take() else {
        return ExitCode::FAILURE;
    };
    match writeln!(std::io::stdout(), "{session}") {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn open(app: &Application, found: &Rc<RefCell<Option<String>>>) {
    // Nothing of the browsing is kept.
    let view = WebView::builder()
        .network_session(&NetworkSession::new_ephemeral())
        .build();
    // The site whose page asks for a password must be in sight.
    let host = Label::new(None);
    let done = Button::with_label("I'm signed in");
    let header = HeaderBar::builder()
        .title_widget(&host)
        .decoration_layout(":close")
        .build();
    header.pack_end(&done);
    // Part of the content: a layer surface has no title bar.
    let content = gtk4::Box::new(Orientation::Vertical, 0);
    content.append(&header);
    content.append(&view);
    view.set_vexpand(true);
    let window = ApplicationWindow::builder()
        .application(app)
        .title("Sign in to the trade site")
        .default_width(1000)
        .default_height(800)
        .decorated(false)
        .child(&content)
        .build();
    float(&window);

    let take = Rc::new(clone!(
        #[strong]
        found,
        #[weak]
        view,
        #[weak]
        window,
        move || take_session(&view, &window, &found)
    ));
    done.connect_clicked(clone!(
        #[strong]
        take,
        move |_| take()
    ));
    view.connect_uri_notify(move |view| host.set_text(&shown_origin(&uri(view))));
    view.connect_load_changed(move |view, event| {
        if event == LoadEvent::Finished && is_signed_in(&uri(view)) {
            take();
        }
    });
    view.load_uri(&format!("{SITE}/login"));
    window.present();
}

/// Puts the window over the others, in the middle of the screen; without layer-shell it stays a normal window.
fn float(window: &ApplicationWindow) {
    if !gtk4_layer_shell::is_supported() {
        return;
    }
    window.init_layer_shell();
    window.set_namespace(Some("oriath-gold-login"));
    window.set_layer(Layer::Overlay);
    // Not exclusive: a password manager in another window can still be used.
    window.set_keyboard_mode(KeyboardMode::OnDemand);
}

/// Keeps the session cookie for `main` and closes the window.
fn take_session(view: &WebView, window: &ApplicationWindow, found: &Rc<RefCell<Option<String>>>) {
    let Some(cookies) = view.network_session().and_then(|s| s.cookie_manager()) else {
        return;
    };
    let (window, found) = (window.clone(), Rc::clone(found));
    glib::spawn_future_local(async move {
        let cookies = cookies.cookies_future(SITE).await.unwrap_or_default();
        let session = cookies
            .into_iter()
            .find(|cookie| cookie.clone().name().is_some_and(|name| name == COOKIE))
            .and_then(|mut cookie| cookie.value());
        if let Some(session) = session {
            found.replace(Some(session.into()));
            window.close();
        }
    });
}

fn uri(view: &WebView) -> String {
    view.uri().map(Into::into).unwrap_or_default()
}

/// Scheme and host of a page, as the window's title.
fn shown_origin(uri: &str) -> String {
    uri.splitn(4, '/').take(3).collect::<Vec<_>>().join("/")
}

/// The site sends a signed-in user from the login to the account page. On any other page, the button ends the login.
fn is_signed_in(uri: &str) -> bool {
    uri.strip_prefix(SITE)
        .is_some_and(|path| path == "/my-account" || path.starts_with("/my-account/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_page_ends_the_login() {
        assert!(is_signed_in("https://www.pathofexile.com/my-account"));
        for other in [
            "https://www.pathofexile.com/login",
            "https://www.pathofexile.com/my-accounts",
            "https://www.pathofexile.com.example/my-account",
            "https://steamcommunity.com/openid/login",
            "",
        ] {
            assert!(!is_signed_in(other), "{other}");
        }
    }

    #[test]
    fn the_title_names_the_site_without_the_path() {
        assert_eq!(
            shown_origin("https://steamcommunity.com/openid/login?a=b"),
            "https://steamcommunity.com"
        );
        assert_eq!(shown_origin(""), "");
    }
}

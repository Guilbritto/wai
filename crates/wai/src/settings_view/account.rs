//! Settings > Account: draws `wai_account::view::AccountView` (signed out, waiting for GitHub,
//! signed in with the sync's state) and sends its buttons to the `Account` entity.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::{Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use wai_account::delete;
use wai_account::view::{Action, Tone};
use wai_ext::panel::Tone as Status;

use super::{SettingsView, card, pill_button};
use crate::account::Account;
use crate::appearance::fonts;
use crate::{aurora, campo};

const AVATAR: f32 = 40.;

impl SettingsView {
    /// The Account page's card; none before the workspace hands the account over.
    pub(super) fn account_page(&self, cx: &mut Context<Self>) -> Option<Div> {
        let account = self.data.account.clone()?;
        let (view, avatar, notice) = {
            let a = account.read(cx);
            (a.view(), a.avatar(), a.notice().cloned())
        };
        let picture = match avatar {
            Some(image) => img(image)
                .size(px(AVATAR))
                .rounded_full()
                .into_any_element(),
            None => Icon::new(Lucide::CircleUser)
                .with_size(px(AVATAR))
                .text_color(aurora::nevoa(cx))
                .into_any_element(),
        };
        let lines = view.lines.iter().map(|line| {
            let status = match line.tone {
                Tone::Plain => None,
                Tone::Done => Some(Status::Success),
                Tone::Warning => Some(Status::Warning),
                Tone::Failed => Some(Status::Danger),
            };
            let text = SharedString::from(line.text.clone());
            let el = match status {
                Some(tone) => campo::status(tone, false, text.clone(), cx),
                None => div()
                    .text_size(fonts::ui(cx, 12.))
                    .text_color(aurora::nevoa(cx))
                    .child(text.clone()),
            };
            el.id(SharedString::from(format!("settings-account-line-{text}")))
                .aria_label(text)
                .test_support()
        });
        let head = h_flex()
            .gap_3()
            .items_center()
            .child(div().flex_none().child(picture))
            .child(
                v_flex()
                    .gap(px(2.))
                    .min_w_0()
                    .child(
                        div()
                            .id("settings-account-title")
                            .aria_label(SharedString::from(view.title.clone()))
                            .test_support()
                            .text_size(fonts::ui(cx, 13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(aurora::tinta(cx))
                            .child(view.title.clone()),
                    )
                    .children(lines),
            );
        let code = view.code.clone().map(|code| {
            div().px_4().py_2().child(
                div()
                    .id("settings-account-code")
                    .aria_label(SharedString::from(code.clone()))
                    .test_support()
                    .text_size(fonts::editor(cx, 17.))
                    .font_family(fonts::editor_family(cx))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(aurora::tinta(cx))
                    .child(code),
            )
        });
        let buttons = view.actions.iter().map(|&action| {
            let id = match action {
                Action::SignIn => "settings-account-sign-in",
                Action::Privacy => "settings-account-privacy",
                Action::Cancel => "settings-account-cancel",
                Action::SignOut => "settings-account-sign-out",
                Action::Delete => "settings-account-delete",
            };
            let button = Button::new(id).label(action.label());
            let button = match action {
                Action::SignIn => campo::primary(button, cx).rounded_full(),
                Action::Delete => campo::danger(button, cx).rounded_full(),
                _ => pill_button(button, cx),
            };
            let account = account.clone();
            button.on_click(cx.listener(move |this, _, window, cx| {
                this.account_action(&account, action, window, cx)
            }))
        });
        let row = h_flex()
            .pl_4()
            .pr_3()
            .py_3()
            .gap(px(24.))
            .items_center()
            .child(div().flex_1().min_w_0().child(head))
            .child(h_flex().flex_none().gap_2().children(buttons))
            .debug_selector(|| "settings-account".into());
        // What an account deletion left to say, with the link it needs.
        let notice = notice.map(|notice| {
            let text = SharedString::from(notice.text);
            let link = notice.link.map(|(label, url)| {
                let button = Button::new("settings-account-notice-link").label(label);
                pill_button(button, cx).on_click(move |_, _, cx| cx.open_url(&url))
            });
            h_flex()
                .px_4()
                .py_3()
                .gap_3()
                .items_center()
                .child(
                    div().flex_1().min_w_0().child(
                        campo::status(Status::Warning, false, text.clone(), cx)
                            .id("settings-account-notice")
                            .aria_label(text)
                            .test_support(),
                    ),
                )
                .children(link)
        });
        let mut rows = vec![row];
        rows.extend(code);
        rows.extend(notice);
        Some(card(rows, cx))
    }

    fn account_action(
        &mut self,
        account: &Entity<Account>,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action == Action::Delete {
            return confirm_delete(account.clone(), window, cx);
        }
        account.update(cx, |a, cx| match action {
            Action::SignIn => a.sign_in(cx),
            Action::Privacy => a.open_privacy(cx),
            Action::Cancel => a.cancel(cx),
            Action::SignOut => a.sign_out(cx),
            Action::Delete => {}
        });
    }
}

/// DEL-02: asks before the account and its gist are deleted.
fn confirm_delete(account: Entity<Account>, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let account = account.clone();
        let go = campo::danger(
            Button::new("settings-account-delete-confirm").label(delete::CONFIRM),
            cx,
        )
        .on_click(move |_, window, cx| {
            window.close_dialog(cx);
            account.update(cx, |a, cx| a.delete(cx));
        });
        let cancel = campo::button(
            Button::new("settings-account-delete-cancel")
                .label(delete::CANCEL)
                .on_click(|_, window, cx| window.close_dialog(cx)),
            cx,
        );
        let text = |id: &'static str, text: &'static str| {
            div().id(id).aria_label(text).test_support().child(text)
        };
        let title = text("settings-account-delete-title", delete::CONFIRM_TITLE);
        let body = text("settings-account-delete-body", delete::CONFIRM_BODY);
        campo::alert(dialog, Lucide::UserX, title, body, cx)
            .footer(campo::alert_actions([go, cancel], cx))
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use gpui_kit::test::TestQueryExt as _;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};
    use wai_account::api;
    use wai_account::delete::Accounts;
    use wai_account::engine::Sessions;
    use wai_account::gist::Gists;
    use wai_account::signin::{DeviceCode, Poll};
    use wai_account::store::Stored;
    use wai_settings::Settings;

    use crate::account::Backend;
    use crate::settings_view::Section;
    use crate::workspace::Workspace;
    use crate::workspace::tests::{click, open};

    pub(crate) const DEVICE: &str = r#"{"device_code":"dev-123","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#;

    /// GitHub waiting on the user forever; no account server.
    pub(crate) struct Waiting;

    impl Backend for Waiting {
        fn start(&self) -> anyhow::Result<DeviceCode> {
            Ok(serde_json::from_str(DEVICE)?)
        }

        fn poll(&self, _: &DeviceCode) -> anyhow::Result<Poll> {
            Ok(Poll::Pending)
        }

        fn fetch(&self, _: &str) -> Result<Stored, api::Error> {
            Err(api::Error::Status(500))
        }

        fn sign_out(&self, _: &str) {}

        fn avatar(&self, _: &str) -> anyhow::Result<Vec<u8>> {
            anyhow::bail!("no avatar here")
        }

        fn gists(&self, _: &str) -> Box<dyn Gists + Send> {
            unreachable!("never signed in")
        }

        fn sessions(&self) -> Box<dyn Sessions> {
            unreachable!("never signed in")
        }

        fn accounts(&self) -> Box<dyn Accounts + Send> {
            unreachable!("never signed in")
        }
    }

    pub(crate) fn account_ws(
        cx: &mut TestAppContext,
        backend: Arc<dyn Backend>,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let (workspace, cx) = open(cx, Settings::default());
        workspace.update(cx, |w, cx| w.account.update(cx, |a, _| a.backend = backend));
        workspace.update_in(cx, |w, window, cx| {
            w.open_settings(Section::Account, None, window, cx)
        });
        cx.run_until_parked();
        (workspace, cx)
    }

    pub(crate) fn shows(label: &str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find_by_label(label).is_some()
        })
    }

    #[gpui_kit::test]
    fn account_section_sign_in_opens_device_page(cx: &mut TestAppContext) {
        let (_workspace, cx) = account_ws(cx, Arc::new(Waiting));
        assert!(shows("Sign in with GitHub", cx));
        assert!(shows("Privacy", cx));
        assert_eq!(cx.opened_url(), None);

        click("settings-account-sign-in", cx);
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/login/device")
        );
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("WDJB-MJHT"));
        assert!(shows("Waiting for GitHub…", cx));
        assert!(shows("WDJB-MJHT", cx));
        assert!(shows("Cancel", cx));
        assert!(!shows("Sign in with GitHub", cx));

        // Cancel goes back to signed out; Privacy opens the server's page.
        click("settings-account-cancel", cx);
        assert!(shows("Sign in with GitHub", cx));
        assert!(!shows("Waiting for GitHub…", cx));
        click("settings-account-privacy", cx);
        assert_eq!(
            cx.opened_url().as_deref(),
            Some(wai_account::privacy_url().as_str())
        );
    }
}

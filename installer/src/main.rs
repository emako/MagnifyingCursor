#![windows_subsystem = "windows"]

mod assets;
mod install;

use assets::FILES;
use fluent_gpui_components::{
    ActiveFluentTheme, Backdrop, DialogButton, DialogResult, FluentTheme, PipsNavVisibility,
    SelectorBarItem, ThemeMode, UI_FONT_FAMILY, button, checkbox, combo_box, content_dialog,
    font_icon, icon_button, pips_pager, selector_bar, theme_ripple_overlay, title_bar,
};
use gpui::{
    App, AppContext, Bounds, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, RenderImage, Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, div, img,
    linear_color_stop, linear_gradient, px, rgb, size,
};
use install::{Action, Setup};
use std::sync::Arc;
use windows_sys::Win32::{
    Globalization::GetUserDefaultUILanguage,
    UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
};

const LANGUAGES: [&str; 4] = ["English", "简体中文", "繁體中文", "日本語"];
const PER_PAGE: usize = 6;

struct Installer {
    setup: Setup,
    images: Vec<[Arc<RenderImage>; 2]>,
    lang: usize,
    variant: usize,
    page: usize,
    apply: bool,
    installed: bool,
    notice: Option<Action>,
    confirm: Option<Action>,
    error: Option<String>,
}

impl Installer {
    fn new(setup: Setup) -> Self {
        let lang = match unsafe { GetUserDefaultUILanguage() } {
            0x0404 | 0x0c04 | 0x1404 => 2,
            id if id & 0x3ff == 4 => 1,
            0x0411 => 3,
            _ => 0,
        };
        let installed = setup.installed();
        Self {
            images: FILES
                .iter()
                .map(|file| [file.preview(0), file.preview(1)])
                .collect(),
            variant: setup.active().unwrap_or(0),
            installed: matches!(installed, Ok(true)),
            error: installed.err().map(|e| format!("{e:#}")),
            setup,
            lang,
            page: 0,
            apply: true,
            notice: None,
            confirm: None,
        }
    }

    fn run(&mut self, action: Action, cx: &mut Context<Self>) {
        self.notice = None;
        match self.setup.run(action) {
            Ok(()) => self.notice = Some(action),
            Err(e) => self.error = Some(format!("{e:#}")),
        }
        self.installed = self.setup.installed().unwrap_or(self.installed);
        cx.notify();
    }

    fn request(&mut self, action: Action, cx: &mut Context<Self>) {
        self.confirm = Some(action);
        cx.notify();
    }
}

impl Render for Installer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        FluentTheme::sync_window_appearance(window, cx);
        let theme = cx.fluent_theme().clone();
        let colors = &theme.colors;
        let dark = theme.is_dark();
        let lang = self.lang;
        let t = move |items: [&'static str; 4]| items[lang];
        let mode = if dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        let bar = title_bar("title", "macOS Cursors").icon("cursor").trailing(
            icon_button(
                "theme",
                if dark {
                    "weather_sunny"
                } else {
                    "weather_moon"
                },
            )
            .accessible_name(t([
                "Toggle theme",
                "切换主题",
                "切換主題",
                "テーマ切り替え",
            ]))
            .subtle()
            .on_click(move |w, cx| {
                FluentTheme::set_mode_with_ripple(mode, w.mouse_position(), w, cx);
            }),
        );
        let heading = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("macOS 27"),
                    )
                    .child(div().text_color(colors.text_secondary).child(t([
                        "17 system pointers and 29 extras",
                        "17 个系统指针和 29 个扩展光标",
                        "17 個系統指標和 29 個額外游標",
                        "システム用 17 種と追加の 29 種のカーソル",
                    ]))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(font_icon("globe").size(18.).color(colors.text_secondary))
                    .child(
                        combo_box("locale", LANGUAGES)
                            .width(122.)
                            .selected(Some(lang))
                            .on_select(cx.processor(|view, lang, _, cx| {
                                view.lang = lang;
                                cx.notify();
                            })),
                    ),
            );
        let variants = selector_bar(
            "variant",
            vec![
                SelectorBarItem::new(t(["No shadow", "无阴影", "無陰影", "影なし"])),
                SelectorBarItem::new(t(["Shadow", "带阴影", "有陰影", "影あり"])),
            ],
            self.variant,
        )
        .on_select(cx.processor(|view, index, _, cx| {
            view.variant = index;
            view.notice = None;
            cx.notify();
        }));
        let count = FILES.len().div_ceil(PER_PAGE);
        let pager = pips_pager("pages", count, self.page)
            .max_visible(count)
            .nav_visibility(PipsNavVisibility::Visible)
            .on_select(cx.processor(|view, page, _, cx| {
                view.page = page;
                cx.notify();
            }));
        let start = self.page * PER_PAGE;
        let end = (start + PER_PAGE).min(FILES.len());
        let icons = (start..end).map(|i| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.))
                .flex_1()
                .min_w_0()
                .child(
                    img(self.images[i][self.variant].clone())
                        .id(("cursor", i))
                        .size(px(62.)),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(36.))
                        .text_center()
                        .line_height(px(16.))
                        .text_size(px(12.))
                        .child(FILES[i].labels[lang]),
                )
        });
        let (from, to) = if dark {
            (0x23394e, 0x36324f)
        } else {
            (0xdbf1ff, 0xeee7ff)
        };
        let preview = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(218.))
            .rounded(px(12.))
            .overflow_hidden()
            .border_1()
            .border_color(colors.card_stroke_default)
            .bg(linear_gradient(
                118.,
                linear_color_stop(rgb(from), 0.),
                linear_color_stop(rgb(to), 1.),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl(px(20.))
                    .pr(px(10.))
                    .pt(px(4.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(t([
                        "Preview",
                        "光标预览",
                        "游標預覽",
                        "プレビュー",
                    ])))
                    .child(variants),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_1()
                    .px(px(10.))
                    .pt(px(12.))
                    .children(icons),
            )
            .child(div().flex().justify_center().pb(px(8.)).child(pager));
        let status = match self.notice {
            Some(Action::Install(Some(_))) => t([
                "Applied to your account",
                "已应用到当前账户",
                "已套用至目前帳戶",
                "適用しました",
            ]),
            Some(Action::Install(None)) => t([
                "Both schemes installed",
                "两套方案均已安装",
                "已安裝兩套配置",
                "両方をインストールしました",
            ]),
            Some(Action::Restore) => t([
                "Previous pointers restored",
                "已还原原有指针",
                "已還原原有指標",
                "元のポインターに戻しました",
            ]),
            Some(Action::Uninstall) => t([
                "Uninstalled",
                "已卸载",
                "已解除安裝",
                "アンインストールしました",
            ]),
            None if self.installed => t([
                "Both schemes installed",
                "两套方案均已安装",
                "已安裝兩套配置",
                "両方がインストール済みです",
            ]),
            None => t([
                "Installs both schemes for your account",
                "仅为当前账户安装两套方案",
                "僅為目前帳戶安裝兩套配置",
                "両方を現在のユーザーにインストール",
            ]),
        };
        let options = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                checkbox(
                    "apply-now",
                    t([
                        "Apply selected style now",
                        "立即应用所选样式",
                        "立即套用所選樣式",
                        "選択したスタイルをすぐに適用",
                    ]),
                )
                .checked(self.apply)
                .on_change(cx.processor(|view, apply, _, cx| {
                    view.apply = apply;
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(13.))
                    .text_color(colors.text_secondary)
                    .child(
                        font_icon(if self.installed || self.notice.is_some() {
                            "checkmark_circle"
                        } else {
                            "person"
                        })
                        .size(16.),
                    )
                    .child(status),
            );
        let restore = t(["Restore", "还原", "還原", "元に戻す"]);
        let remove = t(["Uninstall", "卸载", "解除安裝", "アンインストール"]);
        let install = if self.installed && self.apply {
            t(["Apply", "应用", "套用", "適用"])
        } else if self.installed {
            t(["Repair", "修复", "修復", "修復"])
        } else {
            t(["Install", "安装", "安裝", "インストール"])
        };
        let undo = cx.entity();
        let delete = cx.entity();
        let save = cx.entity();
        let actions = div()
            .flex()
            .items_center()
            .justify_between()
            .bg(colors.card_bg_default)
            .border_t_1()
            .border_color(colors.divider_stroke_default)
            .px(px(28.))
            .py(px(18.))
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(
                        button("restore", restore)
                            .icon("arrow_undo")
                            .enabled(self.installed)
                            .on_click(move |_, cx| {
                                undo.update(cx, |v, cx| v.request(Action::Restore, cx))
                            }),
                    )
                    .child(
                        button("uninstall", remove)
                            .icon("delete")
                            .enabled(self.installed)
                            .on_click(move |_, cx| {
                                delete.update(cx, |v, cx| v.request(Action::Uninstall, cx))
                            }),
                    ),
            )
            .child(
                button("install", install)
                    .width(154.)
                    .accent()
                    .icon(if self.installed {
                        "checkmark"
                    } else {
                        "arrow_download"
                    })
                    .on_click(move |_, cx| {
                        save.update(cx, |v, cx| {
                            v.run(Action::Install(v.apply.then_some(v.variant)), cx);
                        })
                    }),
            );
        let uninstall = self.confirm == Some(Action::Uninstall);
        let body = if uninstall {
            t([
                "Remove both schemes and their files? If in use, your original pointers will be restored.",
                "卸载两套方案并移除其文件？若正在使用，将自动还原原有指针。",
                "移除兩套配置及其檔案？若正在使用，會自動還原原有指標。",
                "両方の設定とファイルを削除しますか？使用中の場合は元のポインターに戻します。",
            ])
        } else {
            t([
                "Restore your pointers from before installation? Both schemes will remain available.",
                "还原安装前的指针设置？两套方案会继续保留。",
                "還原安裝前的指標設定？兩套配置會繼續保留。",
                "インストール前のポインターに戻しますか？両方の設定は残ります。",
            ])
        };
        let label = if uninstall { remove } else { restore };
        let confirm = content_dialog("confirm", label)
            .open(self.confirm.is_some())
            .primary_text(label)
            .close_text(t(["Cancel", "取消", "取消", "キャンセル"]))
            .default_button(DialogButton::Close)
            .width(420.)
            .content_height(72.)
            .body(div().child(body))
            .on_result(cx.processor(|v, result, _, cx| {
                if let Some(action) = v.confirm.take()
                    && result == DialogResult::Primary
                {
                    v.run(action, cx);
                }
                cx.notify();
            }));
        let error = content_dialog(
            "error",
            t([
                "Operation failed",
                "操作失败",
                "操作失敗",
                "操作に失敗しました",
            ]),
        )
        .open(self.error.is_some())
        .close_text(t(["OK", "确定", "確定", "閉じる"]))
        .width(480.)
        .content_height(112.)
        .body(div().child(self.error.clone().unwrap_or_default()))
        .on_result(cx.processor(|v, _, _, cx| {
            v.error = None;
            cx.notify();
        }));
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.window_bg())
            .font_family(UI_FONT_FAMILY)
            .text_color(colors.text_primary)
            .text_size(px(14.))
            .child(bar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .w_full()
                    .max_w(px(1040.))
                    .mx_auto()
                    .px(px(28.))
                    .py(px(18.))
                    .gap(px(18.))
                    .child(heading)
                    .child(preview)
                    .child(options),
            )
            .child(actions)
            .child(confirm)
            .child(error)
            .child(theme_ripple_overlay())
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        fluent_gpui_components::init(cx);
        cx.set_text_rendering_mode(gpui::TextRenderingMode::Grayscale);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.observe_keystrokes(|event, window, cx| {
            let key = &event.keystroke;
            let m = &key.modifiers;
            if key.key == "tab" && !(m.control || m.alt || m.platform || m.function) {
                if m.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
            }
        })
        .detach();
        let backdrop = Backdrop::Mica.clamp_supported();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(760.), px(514.)),
                cx,
            ))),
            window_min_size: Some(size(px(680.), px(490.))),
            window_background: backdrop.to_gpui(),
            titlebar: Some(TitlebarOptions {
                title: Some("macOS Cursors".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            ..Default::default()
        };
        let result = Setup::user().and_then(|setup| {
            cx.open_window(options, |window, cx| {
                FluentTheme::sync_window_appearance(window, cx);
                FluentTheme::set_backdrop_initial(backdrop, window, cx);
                let app = cx.new(|_| Installer::new(setup));
                let view = app.downgrade();
                window
                    .observe_window_appearance(move |w, cx| {
                        FluentTheme::sync_window_appearance(w, cx);
                        let _ = view.update(cx, |_, cx| cx.notify());
                    })
                    .detach();
                app
            })
        });
        if let Err(error) = result {
            let message: Vec<u16> = format!("{error:#}\0").encode_utf16().collect();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    message.as_ptr(),
                    windows_sys::w!("macOS Cursors"),
                    MB_ICONERROR,
                );
            }
            cx.quit();
        } else {
            cx.activate(true);
        }
    });
}

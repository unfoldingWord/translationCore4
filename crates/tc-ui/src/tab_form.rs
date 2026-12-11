//! How a `Switcher` draws its options (#1052): with their names, or as icons when the names do
//! not fit one row. Pure, so the host tests it; `ds::Switcher` measures and draws.

/// The form of a whole row. One value for the row, so a row of four icons and one long name
/// (apart from the current option) cannot be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabForm {
    #[default]
    Names,
    Icons,
}

/// The pixels more than the names need before icons give way to names again, so a row dragged
/// across the width where the two meet does not flicker between them.
pub const NAMES_RETURN_SLACK: f64 = 8.0;

/// The form of a row whose names need `needed` pixels in one row and get `available`.
/// `Icons` only when every option has an icon; `last` is the form drawn now.
pub fn tab_form(needed: f64, available: f64, all_have_icons: bool, last: TabForm) -> TabForm {
    if !all_have_icons {
        return TabForm::Names;
    }
    let fits = match last {
        TabForm::Names => needed <= available,
        TabForm::Icons => needed + NAMES_RETURN_SLACK <= available,
    };
    if fits { TabForm::Names } else { TabForm::Icons }
}

/// What one option shows in a row of `form`: its icon, its name as text, and the name given to
/// assistive technology and the tooltip when the text is not shown or is `cut`. The current
/// option's name is cut with "…" when even the icons and that one name do not fit (owner,
/// 2026-12-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shows {
    pub icon: bool,
    pub name: bool,
    /// The name as `aria-label` and as a tooltip: when `name` is false or the name is cut.
    pub hidden_name: bool,
}

pub fn shows(form: TabForm, selected: bool, cut: bool) -> Shows {
    match form {
        TabForm::Names => Shows {
            icon: false,
            name: true,
            hidden_name: false,
        },
        TabForm::Icons => Shows {
            icon: true,
            name: selected,
            hidden_name: !selected || cut,
        },
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn form() -> impl Strategy<Value = TabForm> {
        prop_oneof![Just(TabForm::Names), Just(TabForm::Icons)]
    }

    #[test]
    fn inv_switcher_shows_the_current_name() {
        for form in [TabForm::Names, TabForm::Icons] {
            for cut in [false, true] {
                assert!(shows(form, true, cut).name, "{form:?}");
            }
        }
    }

    #[test]
    fn inv_switcher_names_its_options() {
        for form in [TabForm::Names, TabForm::Icons] {
            for selected in [false, true] {
                for cut in [false, true] {
                    let s = shows(form, selected, cut);
                    assert!(s.name || s.hidden_name, "{form:?} {selected} {cut}: named");
                }
            }
        }
    }

    #[test]
    fn a_cut_current_name_is_also_given_whole_to_screen_readers_and_the_tooltip() {
        let s = shows(TabForm::Icons, true, true);
        assert!(s.icon && s.name && s.hidden_name);
        assert!(!shows(TabForm::Icons, true, false).hidden_name);
    }

    #[test]
    fn a_row_with_an_option_without_icon_keeps_its_names() {
        assert_eq!(
            tab_form(500.0, 280.0, false, TabForm::Names),
            TabForm::Names
        );
        assert_eq!(
            tab_form(500.0, 280.0, false, TabForm::Icons),
            TabForm::Names
        );
    }

    #[test]
    fn names_that_do_not_fit_become_icons_and_come_back_with_room() {
        assert_eq!(tab_form(341.0, 340.0, true, TabForm::Names), TabForm::Icons);
        assert_eq!(tab_form(340.0, 340.0, true, TabForm::Names), TabForm::Names);
        assert_eq!(tab_form(340.0, 345.0, true, TabForm::Icons), TabForm::Icons);
        assert_eq!(tab_form(340.0, 348.0, true, TabForm::Icons), TabForm::Names);
    }

    proptest! {
        /// At one width the row settles on one form: drawing it again does not change it.
        #[test]
        fn inv_switcher_form_is_steady(
            needed in 0.0f64..800.0,
            available in 0.0f64..800.0,
            all in any::<bool>(),
            last in form(),
        ) {
            let once = tab_form(needed, available, all, last);
            prop_assert_eq!(tab_form(needed, available, all, once), once);
        }

        /// A drag by less than the slack back across the width where the form changed does not
        /// change it back.
        #[test]
        fn inv_switcher_form_is_steady_across_a_small_drag(
            needed in 1.0f64..800.0,
            back in 0.0f64..NAMES_RETURN_SLACK,
        ) {
            let icons = tab_form(needed, needed - 0.5, true, TabForm::Names);
            prop_assert_eq!(icons, TabForm::Icons);
            prop_assert_eq!(tab_form(needed, needed + back - 0.01, true, icons), TabForm::Icons);
        }
    }
}

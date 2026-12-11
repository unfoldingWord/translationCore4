//! Responsive presentation of [`crate::ds::Switcher`] options: names when all option labels
//! fit one row, icons (with the current option's name) when they do not. Pure, so the host tests
//! it with unit and property checks.

/// Extra width (px) required to switch from [`TabForm::Icons`] back to [`TabForm::Names`] so
/// dragging across the threshold does not flicker between the two forms.
pub const HYSTERESIS_PX: f64 = 12.0;

/// The row-wide form of a [`crate::ds::Switcher`] whose options all carry icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabForm {
    Names,
    Icons,
}

/// How one option inside a [`crate::ds::Switcher`] renders for the current [`TabForm`] and
/// selection state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabPresentation {
    NameOnly,
    IconAndName,
    IconOnly,
}

impl TabPresentation {
    /// Whether this tab renders its icon glyph.
    #[must_use]
    pub const fn show_icon(self) -> bool {
        matches!(self, Self::IconAndName | Self::IconOnly)
    }

    /// Whether this tab renders its visible label text.
    #[must_use]
    pub const fn show_label(self) -> bool {
        matches!(self, Self::NameOnly | Self::IconAndName)
    }

    /// Whether this tab needs `aria-label` because its label text is hidden or truncated.
    #[must_use]
    pub const fn needs_aria_label(self, truncated: bool) -> bool {
        match self {
            Self::IconOnly => true,
            Self::IconAndName => truncated,
            Self::NameOnly => false,
        }
    }

    /// Whether this tab needs a hover/focus tooltip because its label text is hidden or truncated.
    #[must_use]
    pub const fn needs_tooltip(self, truncated: bool) -> bool {
        self.needs_aria_label(truncated)
    }
}

/// How a single option renders given the row's `form` and whether it is `selected`.
#[must_use]
pub const fn tab_presentation(form: TabForm, selected: bool) -> TabPresentation {
    match (form, selected) {
        (TabForm::Names, _) => TabPresentation::NameOnly,
        (TabForm::Icons, true) => TabPresentation::IconAndName,
        (TabForm::Icons, false) => TabPresentation::IconOnly,
    }
}

/// Chooses [`TabForm`] for a row whose options have `name_widths` (px) separated by `gap` (px)
/// inside `row_width` (px). Switches back from [`TabForm::Icons`] to [`TabForm::Names`] only once
/// `row_width` exceeds the needed width by [`HYSTERESIS_PX`].
#[must_use]
pub fn tab_form(
    name_widths: &[f64],
    gap: f64,
    row_width: f64,
    all_have_icons: bool,
    last: TabForm,
) -> TabForm {
    if !all_have_icons || name_widths.is_empty() {
        return TabForm::Names;
    }
    if !row_width.is_finite() || row_width <= 0.0 {
        return last;
    }
    let gaps = f64::from(u32::try_from(name_widths.len().saturating_sub(1)).unwrap_or(u32::MAX));
    let needed = name_widths.iter().sum::<f64>() + gap * gaps;
    let threshold = match last {
        TabForm::Names => needed,
        TabForm::Icons => needed + HYSTERESIS_PX,
    };
    if row_width >= threshold {
        TabForm::Names
    } else {
        TabForm::Icons
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inv_switcher_shows_the_current_name() {
        let names_selected = tab_presentation(TabForm::Names, true);
        assert!(names_selected.show_label());
        assert!(!names_selected.show_icon());

        let icons_selected = tab_presentation(TabForm::Icons, true);
        assert!(icons_selected.show_label());
        assert!(icons_selected.show_icon());

        let icons_unselected = tab_presentation(TabForm::Icons, false);
        assert!(!icons_unselected.show_label());
        assert!(icons_unselected.show_icon());
    }

    #[test]
    fn inv_switcher_names_its_options() {
        for form in [TabForm::Names, TabForm::Icons] {
            for selected in [false, true] {
                let pres = tab_presentation(form, selected);
                let cases: &[bool] = match pres {
                    TabPresentation::IconAndName => &[false, true],
                    TabPresentation::NameOnly | TabPresentation::IconOnly => &[false],
                };
                for &truncated in cases {
                    assert!(
                        (pres.show_label() && !truncated) || pres.needs_aria_label(truncated),
                        "INV-SWITCHER-NAMES-ITS-OPTIONS: {pres:?} (truncated={truncated}) has neither full visible text nor aria-label"
                    );
                    assert_eq!(
                        pres.needs_tooltip(truncated),
                        !pres.show_label() || (pres == TabPresentation::IconAndName && truncated)
                    );
                }
            }
        }
    }

    #[test]
    fn tab_form_requires_every_option_to_have_an_icon() {
        let widths = [80.0, 90.0, 100.0, 110.0];
        assert_eq!(
            tab_form(&widths, 2.0, 120.0, false, TabForm::Names),
            TabForm::Names
        );
        assert_eq!(
            tab_form(&widths, 2.0, 120.0, false, TabForm::Icons),
            TabForm::Names
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    mod prop_tests {
        use proptest::prelude::*;

        use super::super::*;

        proptest! {
            #[test]
            fn inv_switcher_form_is_steady(
                name_widths in proptest::collection::vec(20.0_f64..150.0, 1..=8),
                gap in 0.0_f64..10.0,
                row_width in 50.0_f64..1200.0,
                all_have_icons in any::<bool>(),
                last_icons in any::<bool>(),
            ) {
                let last = if last_icons { TabForm::Icons } else { TabForm::Names };
                let next = tab_form(&name_widths, gap, row_width, all_have_icons, last);

                // Idempotent at a fixed width: re-evaluating with the resulting form never flips back.
                prop_assert_eq!(
                    tab_form(&name_widths, gap, row_width, all_have_icons, next),
                    next,
                    "INV-SWITCHER-FORM-IS-STEADY: form flickered at fixed width {}",
                    row_width
                );

                let needed = name_widths.iter().sum::<f64>()
                    + gap * f64::from(u32::try_from(name_widths.len().saturating_sub(1)).unwrap_or(u32::MAX));

                if all_have_icons {
                    if row_width >= needed + HYSTERESIS_PX {
                        prop_assert_eq!(next, TabForm::Names);
                    }
                    if row_width < needed {
                        prop_assert_eq!(next, TabForm::Icons);
                    }
                    // Inside the hysteresis band, the previous form holds.
                    if row_width >= needed && row_width < needed + HYSTERESIS_PX {
                        prop_assert_eq!(next, last);
                    }
                } else {
                    prop_assert_eq!(next, TabForm::Names);
                }
            }
        }
    }
}

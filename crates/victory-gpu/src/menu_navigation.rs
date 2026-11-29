//! Page navigation shared by the F1 settings, bindings and save picker.
//! Work in visible row positions, not setting indices: each console hides the
//! other console's resolution row. Page keys clamp; arrows still wrap.

#[derive(Clone, Copy, Debug)]
pub(crate) enum Jump {
    PageUp,
    PageDown,
    First,
    Last,
}

pub(crate) fn destination(at: usize, total: usize, size: usize, jump: Jump) -> usize {
    let last = total.saturating_sub(1);
    let at = at.min(last);
    match jump {
        Jump::PageUp => at.saturating_sub(size.max(1)),
        Jump::PageDown => at.saturating_add(size.max(1)).min(last),
        Jump::First => 0,
        Jump::Last => last,
    }
}

pub(crate) fn window(at: usize, total: usize, size: usize) -> std::ops::Range<usize> {
    let size = size.max(1);
    let first = at.min(total.saturating_sub(1)) / size * size;
    first..first.saturating_add(size).min(total)
}

pub(crate) fn caption(at: usize, total: usize, size: usize) -> String {
    let size = size.max(1);
    let page = at.min(total.saturating_sub(1)) / size + 1;
    format!("PAGE {page}/{}   PGUP/PGDN PAGE   HOME/END FIRST/LAST", total.div_ceil(size).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_jumps_keep_the_offset_and_clamp_at_both_ends() {
        assert_eq!(destination(7, 46, 20, Jump::PageDown), 27);
        assert_eq!(destination(27, 46, 20, Jump::PageDown), 45);
        assert_eq!(destination(45, 46, 20, Jump::PageDown), 45);
        assert_eq!(destination(27, 46, 20, Jump::PageUp), 7);
        assert_eq!(destination(7, 46, 20, Jump::PageUp), 0);
        assert_eq!(destination(0, 46, 20, Jump::PageUp), 0);
    }

    #[test]
    fn home_and_end_select_first_and_last_visible_positions() {
        assert_eq!(destination(23, 46, 20, Jump::First), 0);
        assert_eq!(destination(23, 46, 20, Jump::Last), 45);
        for jump in [Jump::PageUp, Jump::PageDown, Jump::First, Jump::Last] {
            assert_eq!(destination(0, 1, 20, jump), 0);
            assert_eq!(destination(99, 0, 20, jump), 0);
        }
    }

    #[test]
    fn pages_include_partial_last_page_and_stay_in_bounds() {
        assert_eq!(window(19, 46, 20), 0..20);
        assert_eq!(window(20, 46, 20), 20..40);
        assert_eq!(window(45, 46, 20), 40..46);
        assert_eq!(window(99, 46, 20), 40..46);
        assert_eq!(window(0, 0, 20), 0..0);
        for total in 1..100 {
            for at in 0..total {
                assert!(window(at, total, 20).contains(&at));
            }
        }
    }

    #[test]
    fn captions_match_the_visible_page() {
        assert!(caption(0, 46, 20).starts_with("PAGE 1/3"));
        assert!(caption(20, 46, 20).starts_with("PAGE 2/3"));
        assert!(caption(45, 46, 20).starts_with("PAGE 3/3"));
        assert!(caption(0, 1, 20).starts_with("PAGE 1/1"));
        assert!(caption(0, 0, 20).starts_with("PAGE 1/1"));
        assert!(caption(45, 46, 20).len() <= 60);
    }
}

//! Tab widths: tabs shrink evenly down to a minimum, and the strip scrolls below that.

use fx_app::{Explorer, Tab};

/// One thing in the strip, left to right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    /// The chip heading the group with this id.
    Chip(u64),
    /// The tab at this index.
    Tab(usize),
}

/// Every group gets a chip in front of its first tab; hidden tabs get nothing.
pub fn items(explorer: &Explorer) -> Vec<Item> {
    let mut items = Vec::new();
    let mut open = None;
    for (index, group) in explorer.tabs().iter().map(Tab::group).enumerate() {
        if group != open {
            items.extend(group.map(Item::Chip));
            open = group;
        }
        if !explorer.tab_hidden(index) {
            items.push(Item::Tab(index));
        }
    }
    items
}

/// Below this width a tab does not shrink; a title that is naturally shorter keeps its own width.
pub const MIN_TAB_WIDTH: f32 = 84.0;

#[derive(Debug, PartialEq)]
pub struct Fit {
    pub widths: Vec<f32>,
    pub scrolls: bool,
}

/// Widths for tabs of the `natural` widths that share `available` points.
pub fn fit(natural: &[f32], available: f32) -> Fit {
    let scrolls = natural.iter().map(|w| w.min(MIN_TAB_WIDTH)).sum::<f32>() > available;
    let cap = if scrolls {
        MIN_TAB_WIDTH
    } else {
        cap(natural, available)
    };
    Fit {
        widths: natural.iter().map(|w| w.min(cap)).collect(),
        scrolls,
    }
}

/// The width the widest tabs are cut to so that all tabs take at most `available` in total.
fn cap(natural: &[f32], available: f32) -> f32 {
    let mut sorted = natural.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut left = available;
    for (done, width) in sorted.iter().enumerate() {
        let share = left / (sorted.len() - done) as f32;
        if *width > share {
            // Whole points keep tab edges crisp.
            return share.floor().max(MIN_TAB_WIDTH);
        }
        left -= width;
    }
    f32::INFINITY
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(natural: &[f32], available: f32) -> (Vec<f32>, bool) {
        let fit = fit(natural, available);
        (fit.widths, fit.scrolls)
    }

    #[test]
    fn tabs_that_fit_keep_their_natural_width() {
        assert_eq!(widths(&[60.0, 120.0], 180.0), (vec![60.0, 120.0], false));
        assert_eq!(widths(&[], 0.0), (vec![], false));
    }

    #[test]
    fn the_widest_tabs_shrink_evenly_first() {
        assert_eq!(
            widths(&[60.0, 200.0, 150.0], 300.0),
            (vec![60.0, 120.0, 120.0], false)
        );
        assert_eq!(widths(&[200.0; 3], 400.0), (vec![133.0; 3], false));
    }

    #[test]
    fn below_the_minimum_the_strip_scrolls() {
        assert_eq!(
            widths(&[200.0, 200.0, 60.0], 227.0),
            (vec![84.0, 84.0, 60.0], true)
        );
        assert_eq!(
            widths(&[200.0, 200.0, 60.0], 228.0),
            (vec![84.0, 84.0, 60.0], false)
        );
    }
}

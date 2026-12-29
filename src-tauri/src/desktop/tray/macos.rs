use objc2::{rc::Retained, runtime::AnyObject, AnyThread};
use objc2_app_kit::{
    NSAttributedStringNSStringDrawing, NSFont, NSFontAttributeName, NSMutableParagraphStyle,
    NSParagraphStyleAttributeName, NSTextAlignment, NSTextTab,
};
use objc2_foundation::{NSArray, NSAttributedString, NSDictionary, NSString};

fn label(
    text: &str,
    font: &NSFont,
    style: &NSMutableParagraphStyle,
) -> Retained<NSAttributedString> {
    // SAFETY: both AppKit attribute keys are paired with their documented object
    // types. Leaving the color unset preserves system highlighting and contrast.
    unsafe {
        let attributes = NSDictionary::from_slices(
            &[NSFontAttributeName, NSParagraphStyleAttributeName],
            &[font as &AnyObject, style as &AnyObject],
        );
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(text),
            Some(&attributes),
        )
    }
}

pub(super) fn titles(rows: [(&str, &str); 2]) -> [Retained<NSAttributedString>; 2] {
    let font = NSFont::menuFontOfSize(0.0);
    let style = NSMutableParagraphStyle::new();
    let width = |s| label(s, &font, &style).size().width;
    // Keep a stable width for ordinary readings. Let the longer row expand
    // both tab stops together when either service reports two windows.
    let em = font.pointSize();
    let edge = rows
        .iter()
        .map(|(name, usage)| width(name) + 2.0 * em + width(usage))
        .fold(14.0 * em, f64::max)
        .ceil();
    // SAFETY: an empty options dictionary is valid for right-aligned tabs.
    let tab = unsafe {
        NSTextTab::initWithTextAlignment_location_options(
            NSTextTab::alloc(),
            NSTextAlignment::Right,
            edge,
            &NSDictionary::new(),
        )
    };
    style.setTabStops(Some(&NSArray::from_retained_slice(&[tab])));
    rows.map(|(name, usage)| label(&format!("{name}\t{usage}"), &font, &style))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_right_edges_match_for_single_dual_and_localized_rows() {
        for (a, b) in [
            ("5시간 7%", "주간 2%"),
            ("5시간 100%", "5시간 1%  ·  주간 98%"),
            ("5-hour 7%", "5-hour 100%  ·  Weekly 100%"),
            ("5-hour 7% used", "5-hour 100% left  ·  Weekly 100% left"),
            ("5시간 93% 남음", "5시간 100% 사용  ·  주간 100% 사용"),
            (
                "5시간 62% 사용  ·  주간 33% 사용",
                "5시간 14% 남음  ·  주간 63% 남음",
            ),
            (
                "5-hour 99% used  ·  Weekly 100% used",
                "5-hour 6% left  ·  Weekly 7% left",
            ),
            ("Monitoring off", "Weekly 8%"),
            ("확인 필요", "조회 중…"),
        ] {
            let [left, right] = titles([("Claude Code", a), ("Codex", b)]);
            let (x, y) = (left.size().width, right.size().width);
            assert!(x > 0.0 && y > 0.0);
            assert!((x - y).abs() <= 1.0, "{a} / {b} ended at {x} and {y}");
            assert_eq!(left.string().to_string(), format!("Claude Code\t{a}"));
            assert_eq!(right.string().to_string(), format!("Codex\t{b}"));
        }
    }
}

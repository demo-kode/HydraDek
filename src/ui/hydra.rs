//! Terminal artwork lives only in the space left over after laying out the task list.
use super::*;

const LARGE: &[&str] = &[
    "_#_",
    "#._/###\\_.#",
    "_  |#\\_ ### _/#|  _",
    "__/#   ##*\\_#_/*##   #\\__",
    "/#_.###\\  \\# V V #/  /###._#\\",
    "/##_/#####\\  \\#_#_#/  /#####\\_##\\",
    "V---'##\\:##|  |#:#|  |##:/##'---V",
    "|__/#  #:#|  |#:#|  |#:#  #\\__|",
    "#::#\\ |#:#| /#::#",
    "\\#::#\\|#:#|/#::#/",
    "\\##:###:###:##/",
    "\\####V####/",
    "'#####'",
    "V#V",
];

const SMALL: &[&str] = &[
    "_#_",
    "#_/###\\_#",
    "_  #\\_###_/#  _",
    "_/#\\  # V V #  /#\\_",
    "/#_###\\ \\#_#/ /###_#\\",
    "V--#\\:#| #:# |#:/#--V",
    "-'  #:# #:# #:#  '-",
    "\\#:\\#:#/:#/",
    "\\##V##/",
    "V#V",
];

fn fit(width: u16, height: u16) -> Option<&'static [&'static str]> {
    [LARGE, SMALL].into_iter().find(|art| {
        art.len() + 2 <= height as usize && art.iter().all(|line| line.len() + 4 <= width as usize)
    })
}

pub(super) fn draw(f: &mut Frame, area: Rect, scheme: Scheme) {
    let Some(art) = fit(area.width, area.height) else {
        return;
    };
    let top = area.y + (area.height - art.len() as u16) / 2;
    let (ink, shadow) = scheme.watermark();
    let buf = f.buffer_mut();
    // Keep a common axis through the central head, including on even-width panels.
    for (i, line) in art.iter().enumerate() {
        let x = area.x + (area.width - line.len() as u16) / 2;
        for (j, ch) in line.chars().enumerate() {
            if ch != ' ' {
                buf[(x + j as u16, top + i as u16)]
                    .set_char(ch)
                    .set_fg(if ch == ':' { shadow } else { ink });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_tasks_and_padding_clear() {
        assert_eq!(fit(40, 16), Some(LARGE));
        assert_eq!(fit(40, 15), Some(SMALL));
        assert!(fit(26, 11).is_none());
        assert!(fit(24, 30).is_none());
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(42, 26)).unwrap();
        terminal
            .draw(|f| {
                draw(f, Rect::new(1, 6, 40, 20), Scheme::Phosphor);
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        assert!(buf.content.iter().any(|c| c.symbol() == "#"));
        for y in 0..26 {
            for x in 0..42 {
                if !(7..25).contains(&y) || !(3..39).contains(&x) {
                    assert_eq!(buf[(x, y)].symbol(), " ");
                }
            }
        }
    }
}

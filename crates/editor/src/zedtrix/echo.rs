use super::symbols;
use std::{ops::Range, sync::Arc};

// Values 0 and 1 in the Metal letter record are ordinary and featured calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Kind {
    Typed = 2,
    Completion = 3,
    Selection = 4,
    Match = 5,
}

impl Kind {
    pub fn enabled(self, sources: [bool; 4]) -> bool {
        match self {
            Self::Typed => sources[0],
            Self::Completion => sources[1],
            Self::Selection => sources[2],
            Self::Match => sources[3],
        }
    }

    pub fn order(self, index: usize, length: usize) -> f32 {
        let position = index as f32 / length.saturating_sub(1).max(1) as f32;
        match self {
            Self::Typed => position * 0.31,
            Self::Completion => (position - 0.5).abs() * 0.32,
            Self::Selection => position.min(1. - position) * 0.46,
            Self::Match => (1. - position) * 0.26,
        }
    }
}

pub(super) const LIMIT: usize = 40;

pub(super) fn boundary(input: &str) -> bool {
    matches!(
        input.as_bytes(),
        [b' '
            | b'\t'
            | b'\n'
            | b'('
            | b')'
            | b'['
            | b']'
            | b'{'
            | b'}'
            | b'.'
            | b','
            | b':'
            | b';'
            | b'='
            | b'+'
            | b'-'
            | b'*'
            | b'/'
            | b'<'
            | b'>'
            | b'!']
    )
}

pub(super) fn identifier(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

pub(super) fn safe_word(name: &str) -> bool {
    if !(2..=LIMIT).contains(&name.len()) || !symbols::valid(name) {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    ![
        "passwd",
        "password",
        "api_key",
        "apikey",
        "accesskey",
        "privatekey",
        "auth_token",
        "refresh_token",
        "session_token",
        "secret",
        "credential",
        "ghp_",
        "github_pat_",
        "akia",
        "xoxb_",
        "sk_live_",
        "sk_test_",
    ]
    .iter()
    .any(|pattern| lower.contains(pattern))
        && !name
            .as_bytes()
            .windows(8)
            .any(|part| part.iter().all(u8::is_ascii_digit))
        && (name.len() < 28
            || name.contains(['.', '_'])
            || !name.bytes().any(|b| b.is_ascii_digit()))
}

// Some buffers have no parser or are between syntax snapshots. Be conservative
// on lines with open quotes or comments even when no syntax node is available.
pub(super) fn plain_prefix(prefix: &str, python: bool) -> bool {
    let mut quote = None;
    let mut escaped = false;
    let mut chars = prefix.chars().peekable();
    while let Some(ch) = chars.next() {
        if let Some(delimiter) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == delimiter {
                quote = None;
            }
        } else if matches!(ch, '\'' | '"' | '`') {
            quote = Some(ch);
        } else if ch == '#' || (!python && ch == '/' && matches!(chars.peek(), Some('/' | '*'))) {
            return false;
        }
    }
    quote.is_none()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Site {
    pub range: Range<usize>,
    pub kind: Kind,
}

pub(super) struct Echo {
    pub site: Site,
    pub text: Arc<str>,
    pub serial: u32,
    pub born: f32,
    pub until: f32,
    pub y: f32,
}

#[derive(Default)]
pub(super) struct State {
    pub live: Vec<Echo>,
    serial: u32,
    candidate: Option<(Site, f32, bool)>,
}

impl State {
    pub fn prune(&mut self, now: f32, sources: [bool; 4], mut valid: impl FnMut(&Echo) -> bool) {
        self.live
            .retain(|echo| echo.until > now && echo.site.kind.enabled(sources) && valid(echo));
    }

    pub fn observe(&mut self, site: Option<Site>, now: f32) -> Option<Site> {
        let Some(site) = site else {
            self.candidate = None;
            return None;
        };
        if let Some((previous, since, fired)) = &mut self.candidate
            && *previous == site
        {
            if *fired {
                if site.kind == Kind::Selection
                    && let Some(echo) = self.live.iter_mut().find(|echo| echo.site == site)
                {
                    echo.until = echo.until.max(now + 1.25);
                }
                return None;
            }
            let dwell = if site.kind == Kind::Selection {
                0.13
            } else {
                0.38
            };
            if now - *since >= dwell {
                *fired = true;
                return Some(site);
            }
        } else {
            self.candidate = Some((site, now, false));
        }
        None
    }

    pub fn launch(&mut self, site: Site, word: &str, y: f32, now: f32, duration: f32) {
        if !safe_word(word) {
            return;
        }
        if self.live.iter().any(|echo| {
            echo.text.as_ref() == word
                && ((echo.site.kind == Kind::Completion
                    && site.kind == Kind::Typed
                    && now - echo.born < 0.85)
                    || (site.kind == Kind::Match && echo.site.kind != Kind::Match)
                    || (echo.site.kind == site.kind
                        && echo.site.range == site.range
                        && now - echo.born < 0.5))
        }) {
            return;
        }
        self.live.retain(|echo| {
            echo.text.as_ref() != word
                && !(site.kind == Kind::Selection && echo.site.kind == Kind::Selection)
        });
        if self.live.len() >= 3 {
            self.live.remove(0);
        }
        self.serial = self.serial.wrapping_add(1);
        self.live.push(Echo {
            site,
            text: Arc::from(word),
            serial: self.serial,
            born: now,
            until: now + duration.clamp(1.6, 6.),
            y,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn site(kind: Kind, start: usize) -> Site {
        Site {
            kind,
            range: start..start + 5,
        }
    }
    #[test]
    fn effects_have_distinct_reveal_directions() {
        assert!(Kind::Typed.order(0, 9) < Kind::Typed.order(8, 9));
        assert!(Kind::Completion.order(4, 9) < Kind::Completion.order(0, 9));
        assert!(Kind::Selection.order(4, 9) > Kind::Selection.order(8, 9));
        assert!(Kind::Match.order(8, 9) < Kind::Match.order(0, 9));
    }
    #[test]
    fn boundaries_exclude_typing_and_paste() {
        for end in [" ", ".", "(", "\n", ":", ","] {
            assert!(boundary(end));
        }
        for text in ["", "e", "_", "1", "alpha ", "🟢"] {
            assert!(!boundary(text));
        }
    }
    #[test]
    fn only_code_identifiers() {
        for name in ["torch.matmul", "query", "decode_cache", "IoU"] {
            assert!(safe_word(name));
        }
        for name in [
            "two words",
            "query()",
            "a",
            "bad\nname",
            "pɑss",
            "123",
            "a..b",
            "password",
            "ghp_1234",
            "session_token",
            "token12345678",
        ] {
            assert!(!safe_word(name));
        }
        assert!(plain_prefix("path = 'safe' + ", false));
        assert!(plain_prefix("count // ", true));
        for prefix in ["text = '", "# a ", "/* ", "// ", "text = \"abc\\\""] {
            assert!(!plain_prefix(prefix, false));
        }
    }
    #[test]
    fn selection_debounces_holds_then_expires() {
        let mut state = State::default();
        let selection = site(Kind::Selection, 2);
        assert!(state.observe(Some(site(Kind::Selection, 1)), 0.).is_none());
        assert!(state.observe(Some(selection.clone()), 0.1).is_none());
        assert!(state.observe(Some(selection.clone()), 0.18).is_none());
        assert_eq!(
            state.observe(Some(selection.clone()), 0.25),
            Some(selection.clone())
        );
        state.launch(selection.clone(), "alpha", 0., 0.25, 2.);
        assert!(state.observe(Some(selection), 2.).is_none());
        state.prune(2.5, [true; 4], |_| true);
        assert_eq!(state.live.len(), 1);
        assert!(state.observe(None, 2.5).is_none());
        state.prune(3.3, [true; 4], |_| true);
        assert!(state.live.is_empty());
    }
    #[test]
    fn highlights_do_not_loop_or_override_completions() {
        let mut state = State::default();
        let highlight = site(Kind::Match, 1);
        assert!(state.observe(Some(highlight.clone()), 0.).is_none());
        assert_eq!(
            state.observe(Some(highlight.clone()), 0.4),
            Some(highlight.clone())
        );
        assert!(state.observe(Some(highlight.clone()), 3.).is_none());
        state.launch(site(Kind::Completion, 1), "alpha", 0., 0., 3.);
        state.launch(highlight, "alpha", 0., 0.5, 3.);
        state.launch(site(Kind::Typed, 1), "alpha", 0., 0.6, 3.);
        assert_eq!(state.live.len(), 1);
        assert_eq!(
            state.live.first().map(|e| e.site.kind),
            Some(Kind::Completion)
        );
    }
    #[test]
    fn deletion_disabling_and_capacity() {
        let mut state = State::default();
        for (i, word) in ["alpha", "bravo", "gamma", "delta"].iter().enumerate() {
            state.launch(site(Kind::Typed, i), word, 0., 0., 4.);
        }
        assert_eq!(state.live.len(), 3);
        state.prune(1., [true; 4], |echo| echo.text.as_ref() == "delta");
        assert_eq!(state.live.len(), 1);
        state.prune(1., [false, true, true, true], |_| true);
        assert!(state.live.is_empty());
    }
}

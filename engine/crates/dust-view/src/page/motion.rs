//! Keeps transitions and animations going.

use std::time::{Duration, Instant};

use dust_css::{PseudoElement, Spec, Timing, parse_keyframes};
use dust_html::NodeId;
use dust_js::Value;

use super::{Page, Stale};

/// Changes closer together than this look the same, and spare working out all styles anew when a
/// script asks for something many times in a row.
const SAME: f64 = 8.0;

/// Whether the person using this computer has turned animations off.
pub(super) fn still() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let mut on = windows::core::BOOL(1);
    if !cfg!(test) {
        let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&raw mut on as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    }
    !on.as_bool()
}

impl Page {
    /// In milliseconds since the page began.
    pub(super) fn clock(&self) -> f64 {
        self.born.elapsed().as_secs_f64() * 1000.0
    }

    /// What time it is for the styles that are about to be worked out.
    pub(super) fn begin_motion(&mut self) {
        let now = self.clock();
        if self.motion.is_idle() || now - self.moved_at >= SAME {
            self.moved_at = now;
        }
        let waiting = self.pending_sheets > 0;
        let quiet = std::mem::replace(&mut self.unsettled, waiting) || waiting;
        self.motion.begin(self.moved_at, quiet);
    }

    /// When there is a new picture to see, or something to tell scripts.
    pub(super) fn motion_wake(&self) -> Option<Instant> {
        if self.motion.has_events() && self.vm.is_some() {
            return Some(self.born);
        }
        let mut next = self.motion.next()?;
        if !self.in_sight {
            next = next.max(self.moved_at + 1000.0);
        }
        Some(self.born + Duration::from_secs_f64((next / 1000.0).min(1e9)))
    }

    /// Whether anyone can see the page. If not, things move only now and then.
    pub fn set_in_sight(&mut self, yes: bool) {
        if std::mem::replace(&mut self.in_sight, yes) != yes {
            self.show_frames(yes);
        }
    }

    /// Brings what moves to where it is by now.
    pub(super) fn animate(&mut self) {
        self.tell_moves();
        if self.motion_wake().is_none_or(|at| at > Instant::now()) {
            return;
        }
        self.moved_at = self.clock();
        let Some(styles) = &mut self.styles else { return };
        let quick = !self.restyle && self.stale < Stale::Layout;
        match self.motion.tick(self.moved_at, styles).filter(|_| quick) {
            Some(new) if new.is_empty() => {}
            Some(new) => {
                let known = self.tree.as_mut().is_some_and(|t| t.restyle(&new));
                self.stale = self.stale.max(if known { Stale::Drawing } else { Stale::Layout });
            }
            None => {
                self.restyle = true;
                self.stale = Stale::Layout;
            }
        }
        self.tell_moves();
    }

    fn tell_moves(&mut self) {
        for e in self.motion.take_events() {
            if self.vm.is_none() {
                return;
            }
            let pseudo = match e.target.1 {
                None => "",
                Some(PseudoElement::Before) => "::before",
                Some(PseudoElement::After) => "::after",
            };
            let elapsed = Value::Num((e.elapsed / 1000.0) as f64);
            self.hook("moved", &[Value::Num(e.target.0.0 as f64), pseudo.into(), e.kind.into(), e.name.as_str().into(), elapsed]);
        }
    }

    /// A script moves an element itself. `css` is like what `@keyframes` holds; none if that
    /// stays as it was.
    pub(super) fn begin_animation(&mut self, node: NodeId, number: u64, css: Option<&str>, mut spec: Spec, timing: &str, current: f64, held: bool) {
        let tokens = dust_css::tokenize(timing);
        spec.timing = Timing::parse(&tokens).unwrap_or(Timing::LINEAR);
        let base = self.base.clone();
        let keyframes = css.map(|css| parse_keyframes(css, &|text| Self::address(&base, text)));
        let now = self.clock();
        self.motion.ask(node, number, keyframes, spec, now - current, held.then_some(current));
        self.restyle = true;
    }

    pub(super) fn end_animation(&mut self, node: NodeId, number: u64) {
        self.motion.forget(node, number);
        self.restyle = true;
    }
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;

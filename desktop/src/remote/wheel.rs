//! Apply local wheel preferences after converting GPUI units to protocol units.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct WheelSettings {
    pub speed: u16,
    pub reverse: bool,
    pub smooth: bool,
}

impl Default for WheelSettings {
    fn default() -> Self {
        Self {
            speed: 75,
            reverse: true,
            smooth: true,
        }
    }
}

impl WheelSettings {
    pub const MIN_SPEED: u16 = 10;
    pub const MAX_SPEED: u16 = 200;
    pub const ADJUSTABLE: bool = cfg!(any(windows, target_os = "macos"));

    pub(super) fn for_platform(self, host: Option<Platform>) -> Self {
        self.effective(
            Self::ADJUSTABLE,
            cfg!(windows) && host == Some(Platform::Mac),
        )
    }

    fn effective(self, adjustable: bool, windows_to_mac: bool) -> Self {
        Self {
            speed: if adjustable {
                self.speed.clamp(Self::MIN_SPEED, Self::MAX_SPEED)
            } else {
                100
            },
            reverse: windows_to_mac && self.reverse,
            smooth: windows_to_mac && self.smooth,
        }
    }
}

#[derive(Default)]
pub(super) struct Wheel {
    // A session or stream change must never inherit a pending scroll.
    target: Option<(u32, Option<u8>, WheelSettings)>,
    pending: [f32; 2],
    timer: Option<Task<()>>,
}

impl Wheel {
    pub(super) fn update(
        &mut self,
        sid: u32,
        stream: Option<u8>,
        settings: WheelSettings,
        delta: Option<ScrollDelta>,
    ) -> Option<InputEvent> {
        let target = Some((sid, stream, settings));
        if self.target != target {
            *self = Self::default();
            self.target = target;
        }
        if let Some(delta) = delta {
            if settings.speed == 100 && !settings.reverse && !settings.smooth {
                return Some(input::wheel(delta));
            }
            let scale = f32::from(settings.speed) / 100. * if settings.reverse { -1. } else { 1. };
            for (pending, units) in self.pending.iter_mut().zip(input::wheel_units(delta)) {
                let step = units * scale;
                *pending = if pending.signum() * step < 0. {
                    step
                } else {
                    *pending + step
                }
                .clamp(-32000., 32000.);
            }
            if self.timer.is_some() {
                return None;
            }
        } else {
            self.timer = None;
        }
        self.flush(settings.smooth)
    }

    fn flush(&mut self, smooth: bool) -> Option<InputEvent> {
        let [dx, dy] = self.pending.each_mut().map(|pending| {
            let whole = pending.trunc();
            let step = if smooth {
                whole.signum() * (whole.abs() / 3.).ceil()
            } else {
                whole
            };
            *pending -= step;
            step as i16
        });
        (dx != 0 || dy != 0).then_some(InputEvent::Wheel { dx, dy })
    }

    pub(super) fn schedule<V: 'static>(
        &mut self,
        w: &mut Window,
        cx: &mut Context<V>,
        tick: fn(&mut V, &mut Window, &mut Context<V>),
    ) {
        let Some((_, _, settings)) = self.target else {
            return;
        };
        if self.timer.is_some() || !settings.smooth || self.pending.iter().all(|v| v.abs() < 1.) {
            return;
        }
        self.timer = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let _ = this.update_in(cx, tick);
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::{InputEvent, ScrollDelta, Wheel, WheelSettings, input, point, px};

    fn notch() -> ScrollDelta {
        ScrollDelta::Lines(point(-3., 3.))
    }

    #[test]
    fn fork_defaults_apply_speed_on_mac_and_windows_and_motion_options_only_windows_to_mac() {
        let defaults = WheelSettings::default();
        assert_eq!(defaults.effective(true, true), defaults);
        assert_eq!(
            defaults.effective(true, false),
            WheelSettings {
                speed: 75,
                reverse: false,
                smooth: false
            }
        );
        assert_eq!(
            defaults.effective(false, false),
            WheelSettings {
                speed: 100,
                reverse: false,
                smooth: false
            }
        );
        let mut wheel = Wheel::default();
        let first = wheel.update(1, Some(0), defaults, Some(notch()));
        assert_eq!(first, Some(InputEvent::Wheel { dx: -30, dy: -30 }));
        let mut total = (-30, -30);
        let mut ticks = 0;
        while let Some(InputEvent::Wheel { dx, dy }) = wheel.update(1, Some(0), defaults, None) {
            assert!(dx < 0 && dy < 0);
            total.0 += dx;
            total.1 += dy;
            ticks += 1;
            assert!(ticks < 15);
        }
        assert_eq!(total, (-90, -90));
    }

    #[test]
    fn neutral_preserves_native_rounding_and_tuned_wheel_keeps_subpixel_input() {
        let mut wheel = Wheel::default();
        let pixel = ScrollDelta::Pixels(point(px(-0.5), px(0.5)));
        let neutral = WheelSettings::default().effective(false, false);
        assert_eq!(
            wheel.update(1, Some(0), neutral, Some(pixel)),
            Some(input::wheel(pixel))
        );
        let tuned = WheelSettings::default().effective(true, false);
        for _ in 0..2 {
            assert_eq!(wheel.update(1, Some(0), tuned, Some(pixel)), None);
        }
        assert_eq!(
            wheel.update(1, Some(0), tuned, Some(pixel)),
            Some(InputEvent::Wheel { dx: 1, dy: 1 })
        );
        let opposite = ScrollDelta::Pixels(point(px(1.2), px(-1.2)));
        assert_eq!(
            wheel.update(1, Some(0), tuned, Some(opposite)),
            Some(InputEvent::Wheel { dx: -1, dy: -1 })
        );
    }

    #[test]
    fn delayed_scroll_is_dropped_when_session_stream_or_preferences_change() {
        let base = WheelSettings::default();
        for (sid, stream, settings) in [
            (2, Some(0), base),
            (1, Some(1), base),
            (1, None, base),
            (
                1,
                Some(0),
                WheelSettings {
                    reverse: false,
                    ..base
                },
            ),
        ] {
            let mut wheel = Wheel::default();
            assert!(wheel.update(1, Some(0), base, Some(notch())).is_some());
            assert_eq!(wheel.update(sid, stream, settings, None), None);
        }
    }
}

//! App-driven lighting effects: pure functions of time (and inputs such as CPU load)
//! that produce live frames ([`crate::live`]). Nothing here touches flash; the
//! effect only runs while the app sends frames.

use crate::image::channel_to_nibble;
use crate::live::{LiveLed, ALL_LEDS};

/// 8-bit sRGB.
pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Smooth hue cycle.
    Rainbow { period_ms: u32, brightness: u8 },
    /// One colour fading in and out (brightness 0..=7).
    Breathe { color: Rgb, period_ms: u32 },
    /// Steps through up to 6 colours.
    Cycle { colors: [Rgb; 6], count: u8, hold_ms: u32, brightness: u8 },
    /// Flash on / off.
    Strobe { color: Rgb, period_ms: u32 },
    /// Green (idle) to red (busy) by CPU load.
    CpuLoad { brightness: u8 },
    /// One lit LED running along the LED mask (experimental: mask bit order unconfirmed).
    Chase { color: Rgb, period_ms: u32, brightness: u8 },
}

impl Effect {
    pub const NAMES: [&'static str; 6] = ["Rainbow", "Breathing", "Colour cycle", "Strobe", "CPU load", "Chase (experimental)"];

    pub fn name(&self) -> &'static str {
        Self::NAMES[self.index()]
    }

    pub fn index(&self) -> usize {
        match self {
            Effect::Rainbow { .. } => 0,
            Effect::Breathe { .. } => 1,
            Effect::Cycle { .. } => 2,
            Effect::Strobe { .. } => 3,
            Effect::CpuLoad { .. } => 4,
            Effect::Chase { .. } => 5,
        }
    }

    /// Default effect for a menu index.
    pub fn default_for(index: usize, colors: [Rgb; 6]) -> Effect {
        match index {
            1 => Effect::Breathe { color: [0, 160, 255], period_ms: 4000 },
            2 => Effect::Cycle { colors, count: 6, hold_ms: 1500, brightness: 7 },
            3 => Effect::Strobe { color: [255, 255, 255], period_ms: 250 },
            4 => Effect::CpuLoad { brightness: 7 },
            5 => Effect::Chase { color: [255, 60, 0], period_ms: 1200, brightness: 7 },
            _ => Effect::Rainbow { period_ms: 8000, brightness: 7 },
        }
    }
}

/// Inputs sampled by the app each tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inputs {
    /// 0.0..=1.0
    pub cpu: f32,
}

/// One rendered step: lighting state + the colour to show (nibbles, 0 = full).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Output {
    pub led: LiveLed,
    pub color: [u8; 3],
}

pub fn rgb_to_nibbles(c: Rgb) -> [u8; 3] {
    c.map(channel_to_nibble)
}

/// `h` in 0..1, full saturation and value.
pub fn hue(h: f32) -> Rgb {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let x = 1.0 - (h6 % 2.0 - 1.0).abs();
    let (r, g, b) = match h6 as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    [r, g, b].map(|v: f32| (v * 255.0).round() as u8)
}

fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

fn phase(t_ms: u64, period_ms: u32) -> f32 {
    let p = period_ms.max(50) as u64;
    (t_ms % p) as f32 / p as f32
}

/// The frame for time `t_ms` since the effect started.
pub fn render(effect: &Effect, t_ms: u64, inputs: Inputs) -> Output {
    let solid = |brightness: u8, color: Rgb| Output { led: LiveLed::solid(brightness.min(7)), color: rgb_to_nibbles(color) };
    match *effect {
        Effect::Rainbow { period_ms, brightness } => solid(brightness, hue(phase(t_ms, period_ms))),
        Effect::Breathe { color, period_ms } => {
            // Triangle wave over the 8 brightness steps.
            let p = phase(t_ms, period_ms);
            let level = (1.0 - (2.0 * p - 1.0).abs()) * 7.0;
            solid(level.round() as u8, color)
        }
        Effect::Cycle { colors, count, hold_ms, brightness } => {
            let n = count.clamp(1, 6) as u64;
            let i = (t_ms / hold_ms.max(50) as u64 % n) as usize;
            solid(brightness, colors[i])
        }
        Effect::Strobe { color, period_ms } => {
            let on = phase(t_ms, period_ms) < 0.5;
            solid(if on { 7 } else { 0 }, color)
        }
        Effect::CpuLoad { brightness } => {
            let load = inputs.cpu.clamp(0.0, 1.0);
            let c = if load < 0.5 { lerp([0, 255, 0], [255, 255, 0], load * 2.0) } else { lerp([255, 255, 0], [255, 0, 0], load * 2.0 - 1.0) };
            solid(brightness, c)
        }
        Effect::Chase { color, period_ms, brightness } => {
            let i = (phase(t_ms, period_ms) * 10.0) as u16 % 10;
            let mut out = solid(brightness, color);
            out.led.leds = 1 << i;
            out
        }
    }
}

/// Mask with every LED on (re-exported for callers building their own frames).
pub const ALL: u16 = ALL_LEDS;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hues() {
        assert_eq!(hue(0.0), [255, 0, 0]);
        assert_eq!(hue(1.0 / 3.0), [0, 255, 0]);
        assert_eq!(hue(2.0 / 3.0), [0, 0, 255]);
        assert_eq!(hue(1.0), [255, 0, 0]);
    }

    #[test]
    fn rainbow_uses_light_on_and_moves() {
        let e = Effect::Rainbow { period_ms: 6000, brightness: 7 };
        let a = render(&e, 0, Inputs::default());
        let b = render(&e, 2000, Inputs::default());
        assert_eq!(a.led.mode, 2);
        assert_eq!(a.led.leds, ALL);
        assert_eq!(a.color, [0, 15, 15], "red");
        assert_eq!(b.color, [15, 0, 15], "green a third later");
    }

    #[test]
    fn breathe_ramps_brightness() {
        let e = Effect::Breathe { color: [255, 0, 0], period_ms: 1000 };
        assert_eq!(render(&e, 0, Inputs::default()).led.brightness, 0);
        assert_eq!(render(&e, 500, Inputs::default()).led.brightness, 7);
        assert_eq!(render(&e, 250, Inputs::default()).led.brightness, 4);
    }

    #[test]
    fn cycle_strobe_cpu_chase() {
        let mut colors = [[0u8; 3]; 6];
        colors[1] = [0, 0, 255];
        let c = Effect::Cycle { colors, count: 2, hold_ms: 100, brightness: 7 };
        assert_eq!(render(&c, 150, Inputs::default()).color, [15, 15, 0]);
        assert_eq!(render(&c, 250, Inputs::default()).color, [15, 15, 15], "back to colour 1 (black)");
        let s = Effect::Strobe { color: [255, 255, 255], period_ms: 200 };
        assert_eq!(render(&s, 50, Inputs::default()).led.brightness, 7);
        assert_eq!(render(&s, 150, Inputs::default()).led.brightness, 0);
        let cpu = Effect::CpuLoad { brightness: 7 };
        assert_eq!(render(&cpu, 0, Inputs { cpu: 0.0 }).color, [15, 0, 15], "idle green");
        assert_eq!(render(&cpu, 0, Inputs { cpu: 1.0 }).color, [0, 15, 15], "busy red");
        let ch = Effect::Chase { color: [255, 0, 0], period_ms: 1000, brightness: 7 };
        assert_eq!(render(&ch, 0, Inputs::default()).led.leds, 1);
        assert_eq!(render(&ch, 950, Inputs::default()).led.leds, 1 << 9);
    }

    #[test]
    fn names_match_indices() {
        let colors = [[0u8; 3]; 6];
        for (i, name) in Effect::NAMES.iter().enumerate() {
            let e = Effect::default_for(i, colors);
            assert_eq!(e.index(), i);
            assert_eq!(e.name(), *name);
        }
    }
}

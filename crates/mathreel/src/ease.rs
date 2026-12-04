//! Easing curves. All map [0, 1] to roughly [0, 1] with f(0) = 0 and f(1) = 1
//! (except `there_and_back`, which returns to 0).

use crate::m;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    Linear,
    Smooth,
    In,
    Out,
    InOut,
    Back,
    Elastic,
    Bounce,
    ThereAndBack,
}

pub const EASE_NAMES: &[&str] = &["linear", "smooth", "in", "out", "in_out", "back", "elastic", "bounce", "there_and_back"];

impl Ease {
    pub fn parse(s: &str) -> Option<Ease> {
        Some(match s {
            "linear" => Ease::Linear,
            "smooth" => Ease::Smooth,
            "in" | "ease_in" => Ease::In,
            "out" | "ease_out" => Ease::Out,
            "in_out" | "ease_in_out" => Ease::InOut,
            "back" => Ease::Back,
            "elastic" => Ease::Elastic,
            "bounce" => Ease::Bounce,
            "there_and_back" => Ease::ThereAndBack,
            _ => return None,
        })
    }

    pub fn apply(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Ease::Linear => t,
            // Quintic smootherstep: zero velocity and acceleration at both ends.
            Ease::Smooth => t * t * t * (t * (t * 6.0 - 15.0) + 10.0),
            Ease::In => t * t * t,
            Ease::Out => {
                let u = 1.0 - t;
                1.0 - u * u * u
            }
            Ease::InOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    let u = -2.0 * t + 2.0;
                    1.0 - u * u * u / 2.0
                }
            }
            Ease::Back => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                let u = t - 1.0;
                1.0 + c3 * u * u * u + c1 * u * u
            }
            Ease::Elastic => {
                if t <= 0.0 || t >= 1.0 {
                    t
                } else {
                    let c4 = core::f64::consts::TAU / 3.0;
                    m::pow(2.0, -10.0 * t) * m::sin((t * 10.0 - 0.75) * c4) + 1.0
                }
            }
            Ease::Bounce => {
                let n1 = 7.5625;
                let d1 = 2.75;
                if t < 1.0 / d1 {
                    n1 * t * t
                } else if t < 2.0 / d1 {
                    let u = t - 1.5 / d1;
                    n1 * u * u + 0.75
                } else if t < 2.5 / d1 {
                    let u = t - 2.25 / d1;
                    n1 * u * u + 0.9375
                } else {
                    let u = t - 2.625 / d1;
                    n1 * u * u + 0.984375
                }
            }
            Ease::ThereAndBack => {
                let u = if t < 0.5 { 2.0 * t } else { 2.0 - 2.0 * t };
                Ease::Smooth.apply(u)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints() {
        for name in EASE_NAMES {
            let e = Ease::parse(name).unwrap();
            assert!(e.apply(0.0).abs() < 1e-9, "{name}");
            let end = e.apply(1.0);
            if e == Ease::ThereAndBack {
                assert!(end.abs() < 1e-9);
            } else {
                assert!((end - 1.0).abs() < 1e-9, "{name} {end}");
            }
        }
    }
}

//! A number that conditions push on: a base value plus modifiers, each labelled with what put
//! it there.
//!
//! Every rule that lets weather, water, plants or a game change a rate or an amount goes through
//! [`Stat`], so the order of the maths is written once, here, and never invented per rule. The
//! value is always worked out in the same fixed order, whatever order the modifiers were added
//! in:
//!
//! 1. the base, plus every [`Op::Add`];
//! 2. times one plus the sum of every [`Op::Percent`] (never below zero);
//! 3. times each [`Op::Times`], in the order added;
//! 4. replaced by an [`Op::Set`] if there is one (the smallest, if there are several);
//! 5. held within every [`Op::Clamp`].
//!
//! [`Stat::explain`] lists the base and each modifier with its source, so any number in the
//! world can say why it is what it is.
//!
//! A `Stat` holds up to [`Stat::MAX`] modifiers inline and never allocates, so it is cheap to
//! build fresh inside a per-cell loop.

use std::fmt::Write;

/// How a modifier changes a [`Stat`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    /// Add this to the base.
    Add(f64),
    /// A share of the value: 0.5 is half as much again, -0.25 a quarter less. Shares add up
    /// before they apply.
    Percent(f64),
    /// Multiply by this.
    Times(f64),
    /// Replace the value outright.
    Set(f64),
    /// Keep the value within these bounds.
    Clamp(f64, f64),
}

/// One push on a [`Stat`], and what pushed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Modifier {
    pub source: &'static str,
    pub op: Op,
}

/// A base value plus its modifiers. See the module docs for the order they apply in.
#[derive(Clone, Copy, Debug)]
pub struct Stat {
    base: f64,
    mods: [Modifier; Stat::MAX],
    len: usize,
}

const EMPTY: Modifier = Modifier {
    source: "",
    op: Op::Add(0.0),
};

impl Stat {
    /// Most modifiers one stat holds.
    pub const MAX: usize = 8;

    pub fn new(base: f64) -> Self {
        Self {
            base,
            mods: [EMPTY; Self::MAX],
            len: 0,
        }
    }

    /// Adds a modifier. Panics past [`Stat::MAX`]: a number pushed on by that many things at
    /// once wants a rethink, not a bigger array.
    pub fn with(mut self, source: &'static str, op: Op) -> Self {
        self.push(source, op);
        self
    }

    pub fn push(&mut self, source: &'static str, op: Op) {
        assert!(self.len < Self::MAX, "too many modifiers on one stat");
        self.mods[self.len] = Modifier { source, op };
        self.len += 1;
    }

    pub fn base(&self) -> f64 {
        self.base
    }

    pub fn modifiers(&self) -> &[Modifier] {
        &self.mods[..self.len]
    }

    pub fn value(&self) -> f64 {
        let mods = self.modifiers();
        let mut v = self.base;
        for m in mods {
            if let Op::Add(a) = m.op {
                v += a;
            }
        }
        let mut share = 0.0;
        let mut any_share = false;
        for m in mods {
            if let Op::Percent(p) = m.op {
                share += p;
                any_share = true;
            }
        }
        if any_share {
            v *= (1.0 + share).max(0.0);
        }
        for m in mods {
            if let Op::Times(t) = m.op {
                v *= t;
            }
        }
        let set = mods
            .iter()
            .filter_map(|m| match m.op {
                Op::Set(s) => Some(s),
                _ => None,
            })
            .reduce(f64::min);
        if let Some(s) = set {
            v = s;
        }
        for m in mods {
            if let Op::Clamp(lo, hi) = m.op {
                v = v.clamp(lo, hi);
            }
        }
        v
    }

    /// The base and each modifier with its source, one per line, then the value.
    pub fn explain(&self) -> String {
        let mut s = format!("base {}\n", self.base);
        for m in self.modifiers() {
            let _ = match m.op {
                Op::Add(a) => writeln!(s, "{:+} from {}", a, m.source),
                Op::Percent(p) => writeln!(s, "{:+}% from {}", p * 100.0, m.source),
                Op::Times(t) => writeln!(s, "x{} from {}", t, m.source),
                Op::Set(v) => writeln!(s, "= {} from {}", v, m.source),
                Op::Clamp(lo, hi) => writeln!(s, "within {lo}..{hi} from {}", m.source),
            };
        }
        let _ = write!(s, "= {}", self.value());
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_stat_is_its_base() {
        assert_eq!(Stat::new(3.5).value(), 3.5);
    }

    #[test]
    fn add_then_percent_then_times_then_set_then_clamp() {
        let s = Stat::new(1000.0)
            .with("dry year", Op::Times(0.5))
            .with("good soil", Op::Percent(0.2))
            .with("manure", Op::Add(100.0))
            .with("long summer", Op::Percent(0.1));
        // (1000 + 100) x 1.3 x 0.5
        assert!((s.value() - 715.0).abs() < 1e-9);
        assert_eq!(s.with("cap", Op::Clamp(0.0, 500.0)).value(), 500.0);
        assert_eq!(s.with("flooded", Op::Set(0.0)).value(), 0.0);
    }

    #[test]
    fn the_order_modifiers_arrive_in_does_not_change_the_value() {
        let a = Stat::new(10.0)
            .with("a", Op::Add(2.0))
            .with("b", Op::Percent(0.5))
            .with("c", Op::Set(7.0))
            .with("d", Op::Set(4.0));
        let b = Stat::new(10.0)
            .with("d", Op::Set(4.0))
            .with("c", Op::Set(7.0))
            .with("b", Op::Percent(0.5))
            .with("a", Op::Add(2.0));
        assert_eq!(a.value(), b.value());
        assert_eq!(a.value(), 4.0);
    }

    #[test]
    fn shares_never_flip_the_sign() {
        assert_eq!(Stat::new(5.0).with("x", Op::Percent(-1.5)).value(), 0.0);
    }

    #[test]
    fn explain_names_every_source() {
        let e = Stat::new(2.0)
            .with("wind", Op::Times(3.0))
            .with("uphill", Op::Times(1.5))
            .explain();
        assert!(e.contains("from wind") && e.contains("from uphill") && e.ends_with("= 9"));
    }
}
